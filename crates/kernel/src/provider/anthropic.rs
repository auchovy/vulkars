// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! Anthropic Messages `/messages` 流式适配器。

use std::collections::BTreeMap;
use std::time::Duration;

use futures_util::StreamExt;
use protocol::message::{ContentPart, Message, Role};
use protocol::model::TokenUsage;
use serde_json::{Value, json};
use tokio::sync::mpsc;

use super::http;
use super::overlays::{DEFAULT_CHUNK_TIMEOUT_MS, DEFAULT_HEADER_TIMEOUT_MS, merge_json};
use super::sse::SseDecoder;
use super::{ModelProvider, ProviderStream};
use crate::error::{KernelError, ProviderFailure};
use crate::model::{ModelRequest, ModelStreamEvent};

const ANTHROPIC_VERSION: &str = "2023-06-01";
const DEFAULT_MAX_TOKENS: u64 = 8192;

pub(crate) struct AnthropicProvider;

impl ModelProvider for AnthropicProvider {
    fn stream<'a>(&'a self, request: ModelRequest) -> ProviderStream<'a> {
        let (sender, receiver) = mpsc::channel(32);
        tokio::spawn(async move {
            if let Err(error) = pump(request, &sender).await {
                let _ = sender.send(Err(error)).await;
            }
        });
        Box::pin(futures_util::stream::unfold(
            receiver,
            |mut receiver| async move { receiver.recv().await.map(|item| (item, receiver)) },
        ))
    }
}

async fn pump(
    request: ModelRequest,
    sender: &mpsc::Sender<Result<ModelStreamEvent, KernelError>>,
) -> Result<(), KernelError> {
    let base_url = base_url(&request)?;
    let url = format!("{}/messages", base_url.trim_end_matches('/'));
    let header_timeout = Duration::from_millis(
        super::overlays::duration_ms(&request.settings, "headerTimeout")
            .unwrap_or(DEFAULT_HEADER_TIMEOUT_MS),
    );
    let chunk_timeout = Duration::from_millis(
        super::overlays::duration_ms(&request.settings, "chunkTimeout")
            .unwrap_or(DEFAULT_CHUNK_TIMEOUT_MS),
    );
    let total_timeout =
        super::overlays::duration_ms(&request.settings, "timeout").map(Duration::from_millis);

    let client = reqwest::Client::builder().build().map_err(|error| {
        KernelError::Provider(ProviderFailure::transport(
            false,
            true,
            None,
            error.to_string(),
        ))
    })?;
    let mut builder = client
        .post(&url)
        .header("anthropic-version", ANTHROPIC_VERSION)
        .json(&request_body(&request));
    for (key, value) in &request.headers {
        builder = builder.header(key, value);
    }
    let has_api_key_header = request
        .headers
        .keys()
        .any(|key| key.eq_ignore_ascii_case("x-api-key"));
    let has_authorization = request
        .headers
        .keys()
        .any(|key| key.eq_ignore_ascii_case("authorization"));
    if !has_api_key_header {
        if let Some(key) = request.api_key.as_deref().filter(|key| !key.is_empty()) {
            builder = builder.header("x-api-key", key);
        }
    }
    if !has_authorization {
        if let Some(token) = request
            .auth_token
            .as_deref()
            .filter(|token| !token.is_empty())
        {
            builder = builder.bearer_auth(token);
        }
    }

    let response = http::send(builder, header_timeout, total_timeout)
        .await
        .map_err(KernelError::Provider)?;
    let mut stream = response.bytes_stream();
    let mut decoder = SseDecoder::default();
    let mut calls: BTreeMap<usize, PendingCall> = BTreeMap::new();
    let mut input_tokens = 0u64;
    let mut output_tokens = 0u64;
    let mut thinking_tokens = 0u64;
    let mut cache_read_tokens = 0u64;
    let mut cache_write_tokens = 0u64;
    let mut saw_usage = false;
    let mut done = false;

    while !done {
        let next = tokio::time::timeout(chunk_timeout, stream.next()).await;
        let chunk = match next {
            Ok(Some(Ok(chunk))) => chunk,
            Ok(Some(Err(error))) => {
                return Err(KernelError::Provider(http::stream_failure(error)));
            }
            Ok(None) => break,
            Err(_) => {
                return Err(KernelError::Provider(ProviderFailure::transport(
                    true,
                    false,
                    None,
                    "provider stream timed out while waiting for the next chunk",
                )));
            }
        };
        for frame in decoder.push(&chunk) {
            let value: Value = serde_json::from_str(&frame.data).map_err(|error| {
                KernelError::Provider(ProviderFailure::protocol(format!(
                    "invalid Anthropic stream chunk: {error}"
                )))
            })?;
            let kind = value
                .get("type")
                .and_then(Value::as_str)
                .or(frame.event.as_deref())
                .unwrap_or_default();
            match kind {
                "message_start" => {
                    if let Some(usage) = value.pointer("/message/usage") {
                        input_tokens = usage
                            .get("input_tokens")
                            .and_then(Value::as_u64)
                            .unwrap_or(0);
                        output_tokens = usage
                            .get("output_tokens")
                            .and_then(Value::as_u64)
                            .unwrap_or(0);
                        if let Some(tokens) = thinking_usage(usage) {
                            thinking_tokens = tokens;
                        }
                        cache_read_tokens = usage
                            .get("cache_read_input_tokens")
                            .and_then(Value::as_u64)
                            .unwrap_or(0);
                        cache_write_tokens = usage
                            .get("cache_creation_input_tokens")
                            .and_then(Value::as_u64)
                            .unwrap_or(0);
                        saw_usage = true;
                    }
                }
                "content_block_start" => {
                    let index = block_index(&value);
                    let Some(block) = value.get("content_block") else {
                        continue;
                    };
                    let block_type = block.get("type").and_then(Value::as_str).unwrap_or("");
                    match block_type {
                        "tool_use" => {
                            let id = block
                                .get("id")
                                .and_then(Value::as_str)
                                .unwrap_or_default()
                                .to_owned();
                            let name = block
                                .get("name")
                                .and_then(Value::as_str)
                                .unwrap_or_default()
                                .to_owned();
                            let arguments = match block.get("input") {
                                Some(Value::String(text)) => text.clone(),
                                Some(Value::Null) | None => String::new(),
                                Some(Value::Object(map)) if map.is_empty() => String::new(),
                                Some(value) => value.to_string(),
                            };
                            send_event(
                                sender,
                                ModelStreamEvent::ToolInputStarted {
                                    id: id.clone(),
                                    name: name.clone(),
                                },
                            )
                            .await?;
                            calls.insert(
                                index,
                                PendingCall {
                                    id,
                                    name,
                                    arguments,
                                    started: true,
                                },
                            );
                        }
                        "text" => {
                            if let Some(text) = block
                                .get("text")
                                .and_then(Value::as_str)
                                .filter(|text| !text.is_empty())
                            {
                                send_event(sender, ModelStreamEvent::TextDelta(text.to_owned()))
                                    .await?;
                            }
                        }
                        "thinking" => {
                            if let Some(text) = block
                                .get("thinking")
                                .and_then(Value::as_str)
                                .filter(|text| !text.is_empty())
                            {
                                send_event(
                                    sender,
                                    ModelStreamEvent::ReasoningDelta(text.to_owned()),
                                )
                                .await?;
                            }
                        }
                        _ => {}
                    }
                }
                "content_block_delta" => {
                    let index = block_index(&value);
                    let Some(delta) = value.get("delta") else {
                        continue;
                    };
                    match delta.get("type").and_then(Value::as_str).unwrap_or("") {
                        "text_delta" => {
                            if let Some(text) = delta
                                .get("text")
                                .and_then(Value::as_str)
                                .filter(|text| !text.is_empty())
                            {
                                send_event(sender, ModelStreamEvent::TextDelta(text.to_owned()))
                                    .await?;
                            }
                        }
                        "thinking_delta" => {
                            if let Some(text) = delta
                                .get("thinking")
                                .and_then(Value::as_str)
                                .filter(|text| !text.is_empty())
                            {
                                send_event(
                                    sender,
                                    ModelStreamEvent::ReasoningDelta(text.to_owned()),
                                )
                                .await?;
                            }
                        }
                        "input_json_delta" => {
                            if let Some(partial) = delta
                                .get("partial_json")
                                .and_then(Value::as_str)
                                .filter(|partial| !partial.is_empty())
                            {
                                let event = calls.get_mut(&index).and_then(|call| {
                                    call.arguments.push_str(partial);
                                    call.started.then(|| ModelStreamEvent::ToolInputDelta {
                                        id: call.id.clone(),
                                        delta: partial.to_owned(),
                                    })
                                });
                                if let Some(event) = event {
                                    send_event(sender, event).await?;
                                }
                            }
                        }
                        _ => {}
                    }
                }
                "content_block_stop" => {
                    let index = block_index(&value);
                    if let Some(call) = calls.remove(&index) {
                        send_tool_call(sender, call).await?;
                    }
                }
                "message_delta" => {
                    if let Some(usage) = value.get("usage") {
                        if let Some(tokens) = usage.get("output_tokens").and_then(Value::as_u64) {
                            output_tokens = tokens;
                            saw_usage = true;
                        }
                        if let Some(tokens) = thinking_usage(usage) {
                            thinking_tokens = tokens;
                            saw_usage = true;
                        }
                        if let Some(tokens) = usage.get("input_tokens").and_then(Value::as_u64) {
                            input_tokens = tokens;
                            saw_usage = true;
                        }
                        if let Some(tokens) = usage
                            .get("cache_read_input_tokens")
                            .and_then(Value::as_u64)
                        {
                            cache_read_tokens = tokens;
                            saw_usage = true;
                        }
                        if let Some(tokens) = usage
                            .get("cache_creation_input_tokens")
                            .and_then(Value::as_u64)
                        {
                            cache_write_tokens = tokens;
                            saw_usage = true;
                        }
                    }
                }
                "message_stop" => {
                    done = true;
                }
                "error" => {
                    let error = value.get("error");
                    let message = error
                        .and_then(|error| error.get("message"))
                        .and_then(Value::as_str)
                        .or_else(|| error.and_then(Value::as_str))
                        .unwrap_or("provider returned a stream error");
                    return Err(KernelError::Provider(ProviderFailure::protocol(message)));
                }
                _ => {}
            }
        }
    }

    for (_, call) in std::mem::take(&mut calls) {
        if !call.started {
            send_event(
                sender,
                ModelStreamEvent::ToolInputStarted {
                    id: call.id.clone(),
                    name: call.name.clone(),
                },
            )
            .await?;
        }
        send_tool_call(sender, call).await?;
    }
    let usage = saw_usage.then_some(TokenUsage {
        input_tokens,
        // Anthropic 的 output_tokens 包含扩展思考，单独保留可见输出。
        output_tokens: output_tokens.saturating_sub(thinking_tokens),
        reasoning_tokens: thinking_tokens,
        cache_read_tokens,
        cache_write_tokens,
    });
    send_event(sender, ModelStreamEvent::Finished { usage }).await?;
    Ok(())
}

/// 读取 Anthropic 扩展思考用量；旧版响应可能不带该明细。
fn thinking_usage(usage: &Value) -> Option<u64> {
    usage
        .pointer("/output_tokens_details/thinking_tokens")
        .and_then(Value::as_u64)
}

fn block_index(value: &Value) -> usize {
    value
        .get("index")
        .and_then(Value::as_u64)
        .map(|index| index as usize)
        .unwrap_or(0)
}

struct PendingCall {
    id: String,
    name: String,
    arguments: String,
    started: bool,
}

async fn send_tool_call(
    sender: &mpsc::Sender<Result<ModelStreamEvent, KernelError>>,
    call: PendingCall,
) -> Result<(), KernelError> {
    let arguments = if call.arguments.trim().is_empty() {
        json!({})
    } else {
        serde_json::from_str(&call.arguments).unwrap_or(Value::String(call.arguments))
    };
    send_event(
        sender,
        ModelStreamEvent::ToolCall {
            id: call.id,
            name: call.name,
            arguments,
        },
    )
    .await
}

async fn send_event(
    sender: &mpsc::Sender<Result<ModelStreamEvent, KernelError>>,
    event: ModelStreamEvent,
) -> Result<(), KernelError> {
    sender
        .send(Ok(event))
        .await
        .map_err(|_| KernelError::RuntimeStopped)
}

fn base_url(request: &ModelRequest) -> Result<String, KernelError> {
    request
        .settings
        .get("baseURL")
        .and_then(Value::as_str)
        .filter(|base| !base.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| {
            KernelError::Provider(ProviderFailure::protocol(
                "provider baseURL is not configured",
            ))
        })
}

fn request_body(request: &ModelRequest) -> Value {
    let system_parts: Vec<&str> = request
        .messages
        .iter()
        .filter(|message| message.role == Role::System)
        .flat_map(|message| {
            message.parts.iter().filter_map(|part| match part {
                ContentPart::Text { text } if !text.is_empty() => Some(text.as_str()),
                _ => None,
            })
        })
        .collect();
    let mut system_blocks = Vec::new();
    if !request.system_prompt.is_empty() {
        system_blocks.push(json!({ "type": "text", "text": request.system_prompt }));
    }
    for text in system_parts {
        system_blocks.push(json!({ "type": "text", "text": text }));
    }

    let max_tokens = request
        .settings
        .get("maxTokens")
        .or_else(|| request.settings.get("maxOutputTokens"))
        .and_then(Value::as_u64)
        .unwrap_or(DEFAULT_MAX_TOKENS);
    let mut body = json!({
        "model": request.api_model_id,
        "stream": true,
        "max_tokens": max_tokens,
        "messages": encode_messages(request),
    });
    if !system_blocks.is_empty() {
        body["system"] = Value::Array(system_blocks);
    }
    if let Some(temperature) = request.settings.get("temperature").and_then(Value::as_f64) {
        body["temperature"] = json!(temperature);
    }
    if let Some(top_p) = request.settings.get("topP").and_then(Value::as_f64) {
        body["top_p"] = json!(top_p);
    }
    if !request.tools.is_empty() {
        let tools: Vec<Value> = request
            .tools
            .iter()
            .map(|tool| {
                json!({
                    "name": tool.name,
                    "description": tool.description,
                    "input_schema": tool.parameters,
                })
            })
            .collect();
        body["tools"] = Value::Array(tools);
        body["tool_choice"] = json!({ "type": "auto" });
    }
    let object = body.as_object_mut().expect("request body is an object");
    for (key, value) in &request.body {
        let overlay = match object.get(key) {
            Some(existing) => merge_json(existing.clone(), value.clone()),
            None => value.clone(),
        };
        object.insert(key.clone(), overlay);
    }
    body
}

fn encode_messages(request: &ModelRequest) -> Vec<Value> {
    let mut messages: Vec<(String, Vec<Value>)> = Vec::new();
    for message in &request.messages {
        match message.role {
            Role::System => {}
            Role::User => {
                let blocks = user_blocks(message);
                if !blocks.is_empty() {
                    push_message(&mut messages, "user", blocks);
                }
            }
            Role::Assistant => {
                let blocks = assistant_blocks(message);
                if !blocks.is_empty() {
                    push_message(&mut messages, "assistant", blocks);
                }
            }
            Role::Tool => {
                let blocks: Vec<Value> = message
                    .parts
                    .iter()
                    .filter_map(|part| match part {
                        ContentPart::ToolResult(result) => {
                            let mut block = json!({
                                "type": "tool_result",
                                "tool_use_id": result.call_id,
                                "content": result.content,
                            });
                            if result.is_error {
                                block["is_error"] = json!(true);
                            }
                            Some(block)
                        }
                        _ => None,
                    })
                    .collect();
                if !blocks.is_empty() {
                    push_message(&mut messages, "user", blocks);
                }
            }
        }
    }
    messages
        .into_iter()
        .map(|(role, content)| json!({ "role": role, "content": content }))
        .collect()
}

/// 拆分 `data:<mime>;base64,<data>`，非 data URL 或缺少 base64 标记时返回 `None`。
fn data_url(uri: &str) -> Option<(&str, &str)> {
    let rest = uri.strip_prefix("data:")?;
    let (meta, data) = rest.split_once(',')?;
    let media_type = meta.strip_suffix(";base64")?;
    Some((media_type, data))
}

fn user_blocks(message: &Message) -> Vec<Value> {
    let mut blocks = Vec::new();
    for part in &message.parts {
        match part {
            ContentPart::Text { text } => {
                if !text.is_empty() {
                    blocks.push(json!({ "type": "text", "text": text }));
                }
            }
            ContentPart::File {
                uri, mime, name, ..
            } => {
                if mime.starts_with("image/") {
                    if let Some((media_type, data)) = data_url(uri) {
                        blocks.push(json!({
                            "type": "image",
                            "source": {
                                "type": "base64",
                                "media_type": media_type,
                                "data": data,
                            },
                        }));
                    } else {
                        blocks.push(json!({
                            "type": "image",
                            "source": { "type": "url", "url": uri },
                        }));
                    }
                } else if mime == "application/pdf" {
                    if let Some((media_type, data)) = data_url(uri) {
                        blocks.push(json!({
                            "type": "document",
                            "source": {
                                "type": "base64",
                                "media_type": media_type,
                                "data": data,
                            },
                        }));
                    } else {
                        blocks.push(json!({
                            "type": "text",
                            "text": format!("[file] {uri} ({mime})"),
                        }));
                    }
                } else if uri.starts_with("data:") {
                    let name = name.as_deref().unwrap_or("attachment");
                    blocks.push(json!({
                        "type": "text",
                        "text": format!("[file] {name} ({mime})"),
                    }));
                } else {
                    blocks.push(json!({
                        "type": "text",
                        "text": format!("[file] {uri} ({mime})"),
                    }));
                }
            }
            _ => {}
        }
    }
    blocks
}

fn assistant_blocks(message: &Message) -> Vec<Value> {
    let mut blocks = Vec::new();
    for part in &message.parts {
        match part {
            ContentPart::Text { text } => {
                if !text.is_empty() {
                    blocks.push(json!({ "type": "text", "text": text }));
                }
            }
            ContentPart::ToolCall(call) => {
                blocks.push(json!({
                    "type": "tool_use",
                    "id": call.id,
                    "name": call.name,
                    "input": call.arguments,
                }));
            }
            _ => {}
        }
    }
    blocks
}

fn push_message(messages: &mut Vec<(String, Vec<Value>)>, role: &str, blocks: Vec<Value>) {
    match messages.last_mut() {
        Some((last_role, last_blocks)) if last_role == role => last_blocks.extend(blocks),
        _ => messages.push((role.to_owned(), blocks)),
    }
}
