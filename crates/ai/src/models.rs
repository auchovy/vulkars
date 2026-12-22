// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! OpenAI 兼容端点的模型列表探测（对应 TS `ProviderModels.list`）。

use std::time::Duration;

use protocol::provider::ProviderModelsEntry;
use serde::Deserialize;
use serde_json::Value;

use crate::error::ProviderModelsError;
use crate::select::Vendor;

const TIMEOUT: Duration = Duration::from_secs(8);

const TIMEOUT_MESSAGE: &str = "The request timed out. Check the endpoint URL and try again.";
const AUTH_MESSAGE: &str = "The API key is invalid or expired. Check the key and try again.";
const ENDPOINT_MESSAGE: &str = "This endpoint did not return a model list. Check the URL: OpenAI-compatible endpoints usually end with /v1.";
const CONNECTION_MESSAGE: &str =
    "Could not connect to this endpoint. Check the URL and that the server is reachable.";

/// 探测 OpenAI 兼容端点的 `GET {baseURL}/models`；坏条目丢弃，整体失败带稳定 `kind`。
pub async fn list_models(
    base_url: &str,
    api_key: Option<&str>,
) -> Result<Vec<ProviderModelsEntry>, ProviderModelsError> {
    let url = format!("{}/models", base_url.trim_end_matches('/'));
    list_at(&url, api_key, Vendor::OpenAi).await
}

/// 探测指定协议族的模型列表地址。
pub(crate) async fn list_at(
    url: &str,
    api_key: Option<&str>,
    vendor: Vendor,
) -> Result<Vec<ProviderModelsEntry>, ProviderModelsError> {
    let client = reqwest::Client::builder()
        .timeout(TIMEOUT)
        .build()
        .map_err(|error| {
            failure(
                format!("Could not list models from this endpoint: {error}"),
                "provider.models",
            )
        })?;
    let mut request = client.get(url);
    match vendor {
        Vendor::OpenAi => {
            if let Some(key) = api_key.filter(|key| !key.is_empty()) {
                request = request.bearer_auth(key);
            }
        }
        Vendor::Anthropic => {
            request = request.header("anthropic-version", crate::anthropic::ANTHROPIC_VERSION);
            if let Some(key) = api_key.filter(|key| !key.is_empty()) {
                request = request.header("x-api-key", key);
            }
        }
    }
    let response = request.send().await.map_err(map_transport_error)?;
    let status = response.status();
    if !status.is_success() {
        let _ = response.text().await;
        return Err(match status.as_u16() {
            401 | 403 => failure(AUTH_MESSAGE, "provider.models.auth"),
            404 => failure(ENDPOINT_MESSAGE, "provider.models.address"),
            _ => failure(
                format!("Could not list models from this endpoint: HTTP {status}"),
                "provider.models",
            ),
        });
    }
    let body = response.text().await.map_err(map_transport_error)?;
    if body.trim().is_empty() {
        return Err(failure(ENDPOINT_MESSAGE, "provider.models.address"));
    }
    let parsed: Value = serde_json::from_str(&body)
        .map_err(|_| failure(ENDPOINT_MESSAGE, "provider.models.address"))?;
    Ok(parse_entries(&parsed)
        .ok_or_else(|| failure(ENDPOINT_MESSAGE, "provider.models.address"))?)
}

fn map_transport_error(error: reqwest::Error) -> ProviderModelsError {
    if error.is_timeout() {
        return failure(TIMEOUT_MESSAGE, "provider.models.timeout");
    }
    failure(CONNECTION_MESSAGE, "provider.models.connection")
}

fn failure(message: impl Into<String>, kind: &str) -> ProviderModelsError {
    ProviderModelsError {
        message: message.into(),
        kind: kind.to_owned(),
    }
}

/// 解析 `{ "data": [...] }`；外壳不合法返回 `None`，坏条目直接丢弃。
fn parse_entries(value: &Value) -> Option<Vec<ProviderModelsEntry>> {
    let data = value.get("data")?.as_array()?;
    Some(data.iter().filter_map(parse_entry).collect())
}

#[derive(Deserialize)]
struct RawEntry {
    id: String,
    #[serde(default, alias = "display_name")]
    name: Option<String>,
}

fn parse_entry(value: &Value) -> Option<ProviderModelsEntry> {
    serde_json::from_value::<RawEntry>(value.clone())
        .ok()
        .map(|entry| ProviderModelsEntry {
            id: entry.id,
            name: entry.name,
        })
}
