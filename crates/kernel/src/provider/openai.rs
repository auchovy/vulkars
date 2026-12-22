// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! OpenAI 兼容 `/chat/completions` 流式适配器。

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use futures_util::StreamExt;
use protocol::message::{ContentPart, Message, Role};
use protocol::model::TokenUsage;
use serde_json::{Map, Value, json};
use tokio::sync::mpsc;

use super::http;
use super::overlays::{DEFAULT_CHUNK_TIMEOUT_MS, DEFAULT_HEADER_TIMEOUT_MS, merge_json};
use super::sse::SseDecoder;
use super::{ModelProvider, ProviderStream};
use crate::error::{KernelError, ProviderFailure};
use crate::model::{ModelRequest, ModelStreamEvent};

pub(crate) struct OpenAiProvider;

impl ModelProvider for OpenAiProvider {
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
    let url = format!("{}/chat/completions", base_url.trim_end_matches('/'));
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
    let mut builder = client.post(&url).json(&request_body(&request));
    for (key, value) in &request.headers {
        builder = builder.header(key, value);
    }
    let has_authorization = request
        .headers
        .keys()
        .any(|key| key.eq_ignore_ascii_case("authorization"));
    if !has_authorization {
        if let Some(key) = request
            .api_key
            .as_deref()
            .or(request.auth_token.as_deref())
            .filter(|key| !key.is_empty())
        {
            builder = builder.bearer_auth(key);
        }
    }

    let response = http::send(builder, header_timeout, total_timeout)
        .await
        .map_err(KernelError::Provider)?;
    let mut stream = response.bytes_stream();
    let mut decoder = SseDecoder::default();
    let mut calls: BTreeMap<usize, PendingCall> = BTreeMap::new();
    let mut usage: Option<TokenUsage> = None;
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
            if frame.data.trim() == "[DONE]" {
                done = true;
                break;
            }
            let value: Value = serde_json::from_str(&frame.data).map_err(|error| {
                KernelError::Provider(ProviderFailure::protocol(format!(
                    "invalid OpenAI stream chunk: {error}"
                )))
            })?;
            if let Some(error) = value.get("error") {
                let message = error
                    .get("message")
                    .and_then(Value::as_str)
                    .unwrap_or("provider returned a stream error");
                return Err(KernelError::Provider(ProviderFailure::protocol(message)));
            }
            handle_chunk(&request, &value, sender, &mut calls, &mut usage).await?;
        }
    }

    flush_calls(&mut calls, sender).await?;
    sender
        .send(Ok(ModelStreamEvent::Finished { usage }))
        .await
        .map_err(|_| KernelError::RuntimeStopped)?;
    Ok(())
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

#[derive(Default)]
struct PendingCall {
    id: String,
    name: String,
    arguments: String,
    started: bool,
}

async fn handle_chunk(
    request: &ModelRequest,
    value: &Value,
    sender: &mpsc::Sender<Result<ModelStreamEvent, KernelError>>,
    calls: &mut BTreeMap<usize, PendingCall>,
    usage: &mut Option<TokenUsage>,
) -> Result<(), KernelError> {
    if let Some(raw) = value.get("usage").and_then(Value::as_object) {
        let prompt = raw
            .get("prompt_tokens")
            .or_else(|| raw.get("input_tokens"))
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let cache_read = raw
            .get("prompt_tokens_details")
            .and_then(|details| details.get("cached_tokens"))
            .and_then(Value::as_u64)
            .or_else(|| raw.get("cache_read_input_tokens").and_then(Value::as_u64))
            .unwrap_or(0);
        let cache_write = raw
            .get("cache_creation_input_tokens")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let reasoning = raw
            .get("completion_tokens_details")
            .and_then(|details| details.get("reasoning_tokens"))
            .and_then(Value::as_u64)
            .or_else(|| raw.get("reasoning_tokens").and_then(Value::as_u64))
            .unwrap_or(0);
        let completion = raw
            .get("completion_tokens")
            .or_else(|| raw.get("output_tokens"))
            .and_then(Value::as_u64)
            .unwrap_or(0);
        *usage = Some(TokenUsage {
            // OpenAI 的 prompt_tokens 已包含缓存命中部分，扣除后与 Anthropic 口径一致。
            input_tokens: prompt.saturating_sub(cache_read.saturating_add(cache_write)),
            // completion_tokens 是含推理的总输出，单独保留可见输出避免与推理重复累计。
            output_tokens: completion.saturating_sub(reasoning),
            reasoning_tokens: reasoning,
            cache_read_tokens: cache_read,
            cache_write_tokens: cache_write,
        });
    }
    let Some(delta) = value.pointer("/choices/0/delta") else {
        return Ok(());
    };
    if let Some(content) = delta
        .get("content")
        .and_then(Value::as_str)
        .filter(|content| !content.is_empty())
    {
        sender
            .send(Ok(ModelStreamEvent::TextDelta(content.to_owned())))
            .await
            .map_err(|_| KernelError::RuntimeStopped)?;
    }
    let reasoning_field = request
        .compatibility
        .as_ref()
        .and_then(|compatibility| compatibility.reasoning_field.as_deref());
    let reasoning = reasoning_field
        .and_then(|field| delta.get(field))
        .or_else(|| delta.get("reasoning_content"))
        .or_else(|| delta.get("reasoning"))
        .and_then(Value::as_str)
        .filter(|text| !text.is_empty());
    if let Some(reasoning) = reasoning {
        sender
            .send(Ok(ModelStreamEvent::ReasoningDelta(reasoning.to_owned())))
            .await
            .map_err(|_| KernelError::RuntimeStopped)?;
    }

    let Some(entries) = delta.get("tool_calls").and_then(Value::as_array) else {
        return Ok(());
    };
    for (position, entry) in entries.iter().enumerate() {
        let index = entry
            .get("index")
            .and_then(Value::as_u64)
            .map(|index| index as usize)
            .unwrap_or(position);
        let pending = calls.entry(index).or_default();
        if let Some(id) = entry
            .get("id")
            .and_then(Value::as_str)
            .filter(|id| !id.is_empty())
        {
            pending.id = id.to_owned();
        }
        let function = entry.get("function");
        let arguments = function
            .and_then(|function| function.get("arguments"))
            .and_then(Value::as_str);
        if let Some(function) = function {
            if let Some(name) = function
                .get("name")
                .and_then(Value::as_str)
                .filter(|name| !name.is_empty() && pending.name.is_empty())
            {
                pending.name = name.to_owned();
            }
            if let Some(arguments) = arguments {
                pending.arguments.push_str(arguments);
            }
        }
        if !pending.started && !pending.id.is_empty() && !pending.name.is_empty() {
            pending.started = true;
            let id = pending.id.clone();
            let name = pending.name.clone();
            let arguments = pending.arguments.clone();
            sender
                .send(Ok(ModelStreamEvent::ToolInputStarted {
                    id: id.clone(),
                    name,
                }))
                .await
                .map_err(|_| KernelError::RuntimeStopped)?;
            if !arguments.is_empty() {
                sender
                    .send(Ok(ModelStreamEvent::ToolInputDelta {
                        id,
                        delta: arguments,
                    }))
                    .await
                    .map_err(|_| KernelError::RuntimeStopped)?;
            }
        } else if pending.started {
            if let Some(arguments) = arguments.filter(|arguments| !arguments.is_empty()) {
                sender
                    .send(Ok(ModelStreamEvent::ToolInputDelta {
                        id: pending.id.clone(),
                        delta: arguments.to_owned(),
                    }))
                    .await
                    .map_err(|_| KernelError::RuntimeStopped)?;
            }
        }
    }
    Ok(())
}

async fn flush_calls(
    calls: &mut BTreeMap<usize, PendingCall>,
    sender: &mpsc::Sender<Result<ModelStreamEvent, KernelError>>,
) -> Result<(), KernelError> {
    for (_, call) in std::mem::take(calls) {
        if !call.started {
            sender
                .send(Ok(ModelStreamEvent::ToolInputStarted {
                    id: call.id.clone(),
                    name: call.name.clone(),
                }))
                .await
                .map_err(|_| KernelError::RuntimeStopped)?;
        }
        let arguments = if call.arguments.trim().is_empty() {
            json!({})
        } else {
            serde_json::from_str(&call.arguments).unwrap_or(Value::String(call.arguments))
        };
        sender
            .send(Ok(ModelStreamEvent::ToolCall {
                id: call.id,
                name: call.name,
                arguments,
            }))
            .await
            .map_err(|_| KernelError::RuntimeStopped)?;
    }
    Ok(())
}

fn request_body(request: &ModelRequest) -> Value {
    let mut body = json!({
        "model": request.api_model_id,
        "stream": true,
        "messages": encode_messages(request),
    });
    if !request.tools.is_empty() {
        let tools: Vec<Value> = request
            .tools
            .iter()
            .map(|tool| {
                json!({
                    "type": "function",
                    "function": {
                        "name": tool.name,
                        "description": tool.description,
                        "parameters": tool.parameters,
                    }
                })
            })
            .collect();
        body["tools"] = Value::Array(tools);
        body["tool_choice"] = json!("auto");
    }
    if let Some(max_tokens) = request
        .settings
        .get("maxTokens")
        .or_else(|| request.settings.get("maxOutputTokens"))
        .and_then(Value::as_u64)
    {
        let field = request
            .compatibility
            .as_ref()
            .and_then(|compatibility| compatibility.max_tokens_field.as_deref())
            .unwrap_or("max_tokens");
        body[field] = json!(max_tokens);
    }
    if let Some(temperature) = request.settings.get("temperature").and_then(Value::as_f64) {
        body["temperature"] = json!(temperature);
    }
    if let Some(top_p) = request.settings.get("topP").and_then(Value::as_f64) {
        body["top_p"] = json!(top_p);
    }
    if let Some(effort) = request
        .settings
        .get("reasoningEffort")
        .and_then(Value::as_str)
    {
        body["reasoning_effort"] = json!(effort);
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
    let mut messages = Vec::new();
    if !request.system_prompt.is_empty() {
        messages.push(json!({
            "role": "system",
            "content": request.system_prompt,
        }));
    }
    for message in &request.messages {
        messages.extend(encode_message(message));
    }
    messages
}

fn encode_message(message: &Message) -> Vec<Value> {
    match message.role {
        Role::User | Role::System => {
            let role = if message.role == Role::User {
                "user"
            } else {
                "system"
            };
            vec![json!({ "role": role, "content": encode_content(message) })]
        }
        Role::Assistant => {
            let text = text_content(message);
            let calls: Vec<Value> = message
                .parts
                .iter()
                .filter_map(|part| match part {
                    ContentPart::ToolCall(call) => Some(json!({
                        "id": call.id,
                        "type": "function",
                        "function": {
                            "name": call.name,
                            "arguments": call.arguments.to_string(),
                        }
                    })),
                    _ => None,
                })
                .collect();
            if calls.is_empty() {
                vec![json!({ "role": "assistant", "content": text })]
            } else {
                let content = if text.is_empty() {
                    Value::Null
                } else {
                    Value::String(text)
                };
                vec![json!({
                    "role": "assistant",
                    "content": content,
                    "tool_calls": calls,
                })]
            }
        }
        Role::Tool => message
            .parts
            .iter()
            .filter_map(|part| match part {
                ContentPart::ToolResult(result) => Some(json!({
                    "role": "tool",
                    "tool_call_id": result.call_id,
                    "content": result.content,
                })),
                _ => None,
            })
            .collect(),
    }
}

fn encode_content(message: &Message) -> Value {
    let has_files = message
        .parts
        .iter()
        .any(|part| matches!(part, ContentPart::File { .. }));
    if !has_files {
        return Value::String(text_content(message));
    }
    let mut blocks = Vec::new();
    for part in &message.parts {
        match part {
            ContentPart::Text { text } => {
                blocks.push(json!({ "type": "text", "text": text }));
            }
            ContentPart::File {
                uri, mime, name, ..
            } => {
                if mime.starts_with("image/") {
                    blocks.push(json!({
                        "type": "image_url",
                        "image_url": { "url": uri },
                    }));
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
    Value::Array(blocks)
}

fn text_content(message: &Message) -> String {
    let mut parts = Vec::new();
    for part in &message.parts {
        match part {
            ContentPart::Text { text } => parts.push(text.as_str()),
            ContentPart::Reasoning { text: _ } => {}
            _ => {}
        }
    }
    parts.join("")
}

#[allow(dead_code)]
fn _keep_map(_: Map<String, Value>) -> BTreeSet<String> {
    BTreeSet::new()
}
