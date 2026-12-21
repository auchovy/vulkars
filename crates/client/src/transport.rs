// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! HTTP 请求发送、错误响应解析与 SSE 帧解析。

use reqwest::{RequestBuilder, Response, StatusCode};
use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::error::ClientError;

/// 去掉 base URL 末尾的 `/`，避免拼接路径时出现双斜杠。
pub(crate) fn normalize_base_url(raw: String) -> String {
    raw.trim_end_matches('/').to_owned()
}

/// 发送请求；非 2xx 响应转为 [`ClientError::Status`]。
pub(crate) async fn send(request: RequestBuilder) -> Result<Response, ClientError> {
    let response = request
        .send()
        .await
        .map_err(|error| ClientError::Transport(error.to_string()))?;
    check_status(response).await
}

async fn check_status(response: Response) -> Result<Response, ClientError> {
    if response.status().is_success() {
        return Ok(response);
    }
    let status = response.status().as_u16();
    let body = response.text().await.unwrap_or_default();
    Err(error_from_body(status, &body))
}

/// 解析响应体为 JSON 类型。
pub(crate) async fn read_json<T: DeserializeOwned>(response: Response) -> Result<T, ClientError> {
    let body = response
        .text()
        .await
        .map_err(|error| ClientError::Transport(error.to_string()))?;
    serde_json::from_str(&body)
        .map_err(|error| ClientError::Decode(format!("invalid JSON response: {error}")))
}

/// 把一次性的 SSE 响应体解析成多条 JSON 记录。
pub(crate) async fn read_sse_json<T: DeserializeOwned>(
    response: Response,
) -> Result<Vec<T>, ClientError> {
    let bytes = response
        .bytes()
        .await
        .map_err(|error| ClientError::Transport(error.to_string()))?;
    let mut parser = SseParser::default();
    let frames = parser.push(&bytes);
    frames
        .into_iter()
        .map(|frame| {
            let payload = frame?;
            serde_json::from_str(&payload)
                .map_err(|error| ClientError::Decode(format!("invalid JSON response: {error}")))
        })
        .collect()
}

/// 从 `{ "error": string, "kind"?: string }` 提取错误消息；否则退回原文或状态短语。
pub(crate) fn error_from_body(status: u16, body: &str) -> ClientError {
    if let Some((message, kind)) = extract_error(body) {
        return ClientError::Status {
            status,
            message,
            kind,
        };
    }
    let trimmed = body.trim();
    let message = if trimmed.is_empty() {
        StatusCode::from_u16(status)
            .ok()
            .and_then(|code| code.canonical_reason())
            .unwrap_or("unknown status")
            .to_owned()
    } else {
        trimmed.to_owned()
    };
    ClientError::Status {
        status,
        message,
        kind: None,
    }
}

fn extract_error(body: &str) -> Option<(String, Option<String>)> {
    #[derive(Deserialize)]
    struct ErrorBody {
        #[serde(default)]
        error: Option<String>,
        #[serde(default)]
        message: Option<String>,
        #[serde(default)]
        kind: Option<String>,
    }

    let parsed = serde_json::from_str::<ErrorBody>(body).ok()?;
    let message = parsed.error.or(parsed.message)?;
    Some((message, parsed.kind))
}

/// 增量解析 SSE 字节流：缓存半行数据，在空行处组装一帧的 `data` 负载。
#[derive(Default)]
pub(crate) struct SseParser {
    pending: Vec<u8>,
    data: Vec<String>,
}

impl SseParser {
    /// 喂入一段字节，返回本次新完成的帧负载；解析失败的帧以 `Err` 返回。
    pub(crate) fn push(&mut self, chunk: &[u8]) -> Vec<Result<String, ClientError>> {
        self.pending.extend_from_slice(chunk);
        let mut frames = Vec::new();
        while let Some(index) = self.pending.iter().position(|&byte| byte == b'\n') {
            let mut line: Vec<u8> = self.pending.drain(..=index).collect();
            line.pop();
            if line.last() == Some(&b'\r') {
                line.pop();
            }
            self.process_line(&line, &mut frames);
        }
        frames
    }

    fn process_line(&mut self, line: &[u8], frames: &mut Vec<Result<String, ClientError>>) {
        let Ok(line) = std::str::from_utf8(line) else {
            frames.push(Err(ClientError::Decode(
                "invalid UTF-8 in SSE stream".to_owned(),
            )));
            return;
        };
        if line.is_empty() {
            self.flush_frame(frames);
            return;
        }
        if let Some(rest) = line.strip_prefix("data:") {
            let payload = rest.strip_prefix(' ').unwrap_or(rest);
            self.data.push(payload.to_owned());
        }
    }

    /// 空行结束当前帧；没有 data 行时（注释、心跳等）不产生输出。
    fn flush_frame(&mut self, frames: &mut Vec<Result<String, ClientError>>) {
        if self.data.is_empty() {
            return;
        }
        frames.push(Ok(self.data.join("\n")));
        self.data.clear();
    }
}
