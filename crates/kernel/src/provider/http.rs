// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! provider HTTP 传输公共部分：超时、错误分类、retry-after 与 x-should-retry 解析。

use std::time::Duration;

use reqwest::header::HeaderMap;
use reqwest::{RequestBuilder, Response, StatusCode};

use crate::error::ProviderFailure;

/// 发送请求并映射超时、传输与 HTTP 状态失败。
pub(crate) async fn send(
    builder: RequestBuilder,
    header_timeout: Duration,
    total_timeout: Option<Duration>,
) -> Result<Response, ProviderFailure> {
    let exchange = async {
        match tokio::time::timeout(header_timeout, builder.send()).await {
            Ok(Ok(response)) => Ok(response),
            Ok(Err(error)) => Err(transport_failure(error)),
            Err(_) => Err(ProviderFailure::transport(
                true,
                false,
                None,
                "provider request timed out while waiting for response headers",
            )),
        }
    };
    let response = match total_timeout {
        Some(total) => match tokio::time::timeout(total, exchange).await {
            Ok(result) => result?,
            Err(_) => {
                return Err(ProviderFailure::transport(
                    true,
                    false,
                    None,
                    "provider request timed out",
                ));
            }
        },
        None => exchange.await?,
    };
    if response.status().is_success() {
        return Ok(response);
    }
    let status = response.status();
    let headers = response.headers().clone();
    let body = response.text().await.unwrap_or_default();
    Err(status_failure(status, &headers, &body))
}

/// 读取响应体阶段失败映射。
pub(crate) fn stream_failure(error: reqwest::Error) -> ProviderFailure {
    transport_failure(error)
}

fn transport_failure(error: reqwest::Error) -> ProviderFailure {
    ProviderFailure::transport(
        error.is_timeout(),
        error.is_connect(),
        None,
        error.to_string(),
    )
}

fn status_failure(status: StatusCode, headers: &HeaderMap, body: &str) -> ProviderFailure {
    let retry_after_ms = retry_after_ms(headers);
    let should_retry = should_retry(headers);
    let trimmed = body.trim();
    let message = if trimmed.is_empty() {
        format!("provider returned HTTP {status}")
    } else {
        let preview: String = trimmed.chars().take(1024).collect();
        format!("HTTP {status}: {preview}")
    };
    ProviderFailure::status(
        status.as_u16(),
        retry_after_ms,
        should_retry,
        message,
    )
}

fn retry_after_ms(headers: &HeaderMap) -> Option<u64> {
    if let Some(value) = headers.get("retry-after-ms").and_then(|value| value.to_str().ok()) {
        if let Ok(ms) = value.trim().parse::<u64>() {
            return Some(ms);
        }
    }
    let raw = headers.get("retry-after")?.to_str().ok()?.trim();
    raw.parse::<u64>()
        .ok()
        .map(|seconds| seconds.saturating_mul(1000))
}

fn should_retry(headers: &HeaderMap) -> Option<bool> {
    let value = headers.get("x-should-retry")?.to_str().ok()?.trim();
    if value.eq_ignore_ascii_case("true") {
        Some(true)
    } else if value.eq_ignore_ascii_case("false") {
        Some(false)
    } else {
        None
    }
}
