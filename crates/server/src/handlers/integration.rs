// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 集成域端点：集成目录、密钥/外部/OAuth/命令连接与尝试状态。

use axum::Json;
use axum::extract::rejection::JsonRejection;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use kernel::Kernel;
use protocol::integration::{
    CommandConnectInput, ExternalConnectInput, IntegrationAttempt, IntegrationAttemptStatus,
    IntegrationCommandAttempt, IntegrationCommandAttemptStatus, IntegrationInfo, KeyConnectInput,
    OAuthCompleteInput, OAuthConnectInput, WellknownAddInput,
};
use protocol::location::LocationResponse;

use super::{parse_json, parse_optional_json};
use crate::error::ApiError;
use crate::location;

/// `GET /api/integration`：列出可见集成及其方法、连接。
pub async fn list_integrations(
    State(kernel): State<Kernel>,
    headers: HeaderMap,
    raw_query: axum::extract::RawQuery,
) -> Result<Json<LocationResponse<Vec<IntegrationInfo>>>, ApiError> {
    let directory = location::request_directory(&headers, raw_query.0.as_deref());
    let data = kernel.list_integrations().await?;
    Ok(Json(location::response(directory, data)))
}

/// `GET /api/integration/{integration_id}`：读取单个集成。
pub async fn get_integration(
    State(kernel): State<Kernel>,
    Path(integration_id): Path<String>,
    headers: HeaderMap,
    raw_query: axum::extract::RawQuery,
) -> Result<Json<LocationResponse<IntegrationInfo>>, ApiError> {
    let directory = location::request_directory(&headers, raw_query.0.as_deref());
    let data = kernel.get_integration(integration_id).await?;
    Ok(Json(location::response(directory, data)))
}

/// `POST /api/experimental/integration/wellknown`：添加 well-known 集成来源。
pub async fn add_integration_wellknown(
    State(kernel): State<Kernel>,
    body: Result<Json<WellknownAddInput>, JsonRejection>,
) -> Result<StatusCode, ApiError> {
    let input = parse_json(body)?;
    kernel.add_integration_wellknown(input.url).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /api/integration/{integration_id}/connect/key`：保存 API 密钥凭据。
pub async fn connect_integration_key(
    State(kernel): State<Kernel>,
    Path(integration_id): Path<String>,
    body: Result<Json<KeyConnectInput>, JsonRejection>,
) -> Result<StatusCode, ApiError> {
    let input = parse_json(body)?;
    kernel
        .connect_integration_key(integration_id, input)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /api/integration/{integration_id}/connect/external`：保存外部凭据引用。
pub async fn connect_integration_external(
    State(kernel): State<Kernel>,
    Path(integration_id): Path<String>,
    body: Result<Json<ExternalConnectInput>, JsonRejection>,
) -> Result<StatusCode, ApiError> {
    let input = parse_json(body)?;
    kernel
        .connect_integration_external(integration_id, input)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /api/integration/{integration_id}/connect/oauth`：发起 OAuth 尝试。
pub async fn connect_integration_oauth(
    State(kernel): State<Kernel>,
    Path(integration_id): Path<String>,
    headers: HeaderMap,
    raw_query: axum::extract::RawQuery,
    body: Result<Json<OAuthConnectInput>, JsonRejection>,
) -> Result<Json<LocationResponse<IntegrationAttempt>>, ApiError> {
    let directory = location::request_directory(&headers, raw_query.0.as_deref());
    let input = parse_json(body)?;
    let data = kernel
        .connect_integration_oauth(integration_id, input)
        .await?;
    Ok(Json(location::response(directory, data)))
}

/// `GET /api/integration/{integration_id}/connect/oauth/{attempt_id}`：查询 OAuth 尝试状态。
pub async fn oauth_attempt_status(
    State(kernel): State<Kernel>,
    Path((integration_id, attempt_id)): Path<(String, String)>,
    headers: HeaderMap,
    raw_query: axum::extract::RawQuery,
) -> Result<Json<LocationResponse<IntegrationAttemptStatus>>, ApiError> {
    let directory = location::request_directory(&headers, raw_query.0.as_deref());
    let data = kernel
        .oauth_attempt_status(integration_id, attempt_id)
        .await?;
    Ok(Json(location::response(directory, data)))
}

/// `POST /api/integration/{integration_id}/connect/oauth/{attempt_id}/complete`：完成 OAuth 尝试。
pub async fn complete_oauth_attempt(
    State(kernel): State<Kernel>,
    Path((integration_id, attempt_id)): Path<(String, String)>,
    body: String,
) -> Result<StatusCode, ApiError> {
    let input = parse_optional_json::<OAuthCompleteInput>(&body)?;
    kernel
        .complete_oauth_attempt(integration_id, attempt_id, input)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `DELETE /api/integration/{integration_id}/connect/oauth/{attempt_id}`：取消 OAuth 尝试。
pub async fn cancel_oauth_attempt(
    State(kernel): State<Kernel>,
    Path((integration_id, attempt_id)): Path<(String, String)>,
) -> Result<StatusCode, ApiError> {
    kernel
        .cancel_oauth_attempt(integration_id, attempt_id)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /api/integration/{integration_id}/connect/command`：启动命令认证尝试。
pub async fn connect_integration_command(
    State(kernel): State<Kernel>,
    Path(integration_id): Path<String>,
    headers: HeaderMap,
    raw_query: axum::extract::RawQuery,
    body: Result<Json<CommandConnectInput>, JsonRejection>,
) -> Result<Json<LocationResponse<IntegrationCommandAttempt>>, ApiError> {
    let directory = location::request_directory(&headers, raw_query.0.as_deref());
    let input = parse_json(body)?;
    let data = kernel
        .connect_integration_command(integration_id, input)
        .await?;
    Ok(Json(location::response(directory, data)))
}

/// `GET /api/integration/{integration_id}/connect/command/{attempt_id}`：查询命令尝试状态。
pub async fn command_attempt_status(
    State(kernel): State<Kernel>,
    Path((integration_id, attempt_id)): Path<(String, String)>,
    headers: HeaderMap,
    raw_query: axum::extract::RawQuery,
) -> Result<Json<LocationResponse<IntegrationCommandAttemptStatus>>, ApiError> {
    let directory = location::request_directory(&headers, raw_query.0.as_deref());
    let data = kernel
        .command_attempt_status(integration_id, attempt_id)
        .await?;
    Ok(Json(location::response(directory, data)))
}

/// `DELETE /api/integration/{integration_id}/connect/command/{attempt_id}`：取消命令尝试。
pub async fn cancel_command_attempt(
    State(kernel): State<Kernel>,
    Path((integration_id, attempt_id)): Path<(String, String)>,
) -> Result<StatusCode, ApiError> {
    kernel
        .cancel_command_attempt(integration_id, attempt_id)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
