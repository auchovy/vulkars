// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 模型域端点：可用模型列表与默认模型。

use axum::Json;
use axum::extract::{RawQuery, State};
use axum::http::HeaderMap;
use kernel::Kernel;
use protocol::location::LocationResponse;
use protocol::model::ModelInfo;

use crate::error::ApiError;
use crate::location;

/// `GET /api/model`：按 `types`（可重复）过滤可用模型，默认只返回 chat。
pub async fn list_models(
    State(kernel): State<Kernel>,
    headers: HeaderMap,
    RawQuery(raw): RawQuery,
) -> Result<Json<LocationResponse<Vec<ModelInfo>>>, ApiError> {
    let directory = location::request_directory(&headers, raw.as_deref());
    let types = location::query_values(raw.as_deref(), "types");
    let types = if types.is_empty() { None } else { Some(types) };
    let data = kernel.list_models(types).await?;
    Ok(Json(location::response(directory, data)))
}

/// `GET /api/model/default`：返回会话未显式选择模型时使用的默认模型。
pub async fn default_model(
    State(kernel): State<Kernel>,
    headers: HeaderMap,
    RawQuery(raw): RawQuery,
) -> Result<Json<LocationResponse<Option<ModelInfo>>>, ApiError> {
    let directory = location::request_directory(&headers, raw.as_deref());
    let data = kernel.default_model().await?;
    Ok(Json(location::response(directory, data)))
}
