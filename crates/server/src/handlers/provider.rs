// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! provider 域端点：可用 provider 列表、单个 provider 与端点模型探测。

use axum::Json;
use axum::extract::rejection::JsonRejection;
use axum::extract::{Path, State};
use axum::http::HeaderMap;
use kernel::Kernel;
use protocol::location::LocationResponse;
use protocol::model::{ProviderId, ProviderInfo};
use protocol::provider::{ProviderModelsInput, ProviderModelsResponse};

use super::parse_json;
use crate::error::ApiError;
use crate::location;

/// `GET /api/provider`：返回当前可用的 provider 与位置包装。
pub async fn list_providers(
    State(kernel): State<Kernel>,
    headers: HeaderMap,
    raw_query: axum::extract::RawQuery,
) -> Result<Json<LocationResponse<Vec<ProviderInfo>>>, ApiError> {
    let directory = location::request_directory(&headers, raw_query.0.as_deref());
    let data = kernel.list_providers().await?;
    Ok(Json(location::response(directory, data)))
}

/// `GET /api/provider/{provider_id}`：读取单个 provider；不存在返回 404。
pub async fn get_provider(
    State(kernel): State<Kernel>,
    Path(provider_id): Path<String>,
    headers: HeaderMap,
    raw_query: axum::extract::RawQuery,
) -> Result<Json<LocationResponse<ProviderInfo>>, ApiError> {
    let directory = location::request_directory(&headers, raw_query.0.as_deref());
    let data = kernel
        .get_provider(ProviderId::new(provider_id))
        .await?;
    Ok(Json(location::response(directory, data)))
}

/// `POST /api/experimental/provider/models`：探测 OpenAI 兼容端点的模型列表。
pub async fn list_provider_models(
    State(kernel): State<Kernel>,
    body: Result<Json<ProviderModelsInput>, JsonRejection>,
) -> Result<Json<ProviderModelsResponse>, ApiError> {
    let input = parse_json(body)?;
    let data = kernel.list_provider_models(input).await?;
    Ok(Json(ProviderModelsResponse { data }))
}
