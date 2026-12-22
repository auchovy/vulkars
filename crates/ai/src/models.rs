// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 模型列表探测（对应 TS `ProviderModels.list`）：OpenAI 兼容与 Anthropic 端点共用。
use std::time::Duration;

use protocol::provider::ProviderModelsEntry;
use serde::Deserialize;
use serde_json::Value;

use crate::error::ProviderFailure;
use crate::http;
use crate::select::Vendor;

const TIMEOUT: Duration = Duration::from_secs(8);

const ENDPOINT_MESSAGE: &str = "This endpoint did not return a model list. Check the URL: OpenAI-compatible endpoints usually end with /v1.";

/// 探测指定协议族的模型列表地址；坏条目丢弃，失败走统一标准错误。
pub(crate) async fn list_at(
    url: &str,
    vendor: Vendor,
    api_key: Option<&str>,
    auth_token: Option<&str>,
) -> Result<Vec<ProviderModelsEntry>, ProviderFailure> {
    let client = reqwest::Client::builder()
        .timeout(TIMEOUT)
        .build()
        .map_err(|error| ProviderFailure::transport(false, true, error.to_string()))?;
    let mut request = client.get(url);
    match vendor {
        Vendor::OpenAi => {
            if let Some(key) = api_key.or(auth_token).filter(|key| !key.is_empty()) {
                request = request.bearer_auth(key);
            }
        }
        Vendor::Anthropic => {
            request = request.header("anthropic-version", crate::anthropic::ANTHROPIC_VERSION);
            if let Some(key) = api_key.filter(|key| !key.is_empty()) {
                request = request.header("x-api-key", key);
            }
            if let Some(token) = auth_token.filter(|token| !token.is_empty()) {
                request = request.bearer_auth(token);
            }
        }
    }
    let response = http::send(request, TIMEOUT, None).await?;
    let body = response.text().await.map_err(http::transport_failure)?;
    if body.trim().is_empty() {
        return Err(ProviderFailure::protocol(ENDPOINT_MESSAGE));
    }
    let parsed: Value =
        serde_json::from_str(&body).map_err(|_| ProviderFailure::protocol(ENDPOINT_MESSAGE))?;
    parse_entries(&parsed).ok_or_else(|| ProviderFailure::protocol(ENDPOINT_MESSAGE))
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
