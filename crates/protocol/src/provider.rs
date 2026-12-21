// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! provider 探测接口类型（对应 TS `ProviderModels` 与 provider 组端点）。

use serde::{Deserialize, Serialize};

/// `POST /api/experimental/provider/models` 请求体。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderModelsInput {
    #[serde(rename = "baseURL")]
    pub base_url: String,
    #[serde(
        rename = "apiKey",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub api_key: Option<String>,
}

/// OpenAI 兼容 `/models` 返回的单个模型。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderModelsEntry {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// 探测响应 `{ "data": [...] }`。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderModelsResponse {
    pub data: Vec<ProviderModelsEntry>,
}
