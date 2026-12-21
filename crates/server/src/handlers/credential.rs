// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 凭据域端点：列出、创建、更新标签、激活与删除。

use axum::Json;
use axum::extract::rejection::JsonRejection;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use kernel::Kernel;
use protocol::credential::{
    CredentialCreateInput, CredentialEntry, CredentialUpdate,
};
use protocol::id::CredentialId;
use serde::{Deserialize, Serialize};

use super::parse_json;
use crate::error::ApiError;

#[derive(Serialize)]
pub struct CredentialListResponse {
    pub data: Vec<CredentialEntry>,
}

#[derive(Serialize)]
pub struct CredentialCreateResponse {
    pub data: CredentialEntry,
}

#[derive(Deserialize)]
pub struct CredentialLabelRequest {
    pub label: String,
}

/// `GET /api/credential`：返回全部凭据及其当前激活状态。
pub async fn list_credentials(
    State(kernel): State<Kernel>,
) -> Result<Json<CredentialListResponse>, ApiError> {
    let data = kernel.list_credentials().await?;
    Ok(Json(CredentialListResponse { data }))
}

/// `POST /api/credential`：创建凭据；重复 id 返回 409。
pub async fn create_credential(
    State(kernel): State<Kernel>,
    body: Result<Json<CredentialCreateInput>, JsonRejection>,
) -> Result<Json<CredentialCreateResponse>, ApiError> {
    let input = parse_json(body)?;
    let data = kernel.create_credential(input).await?;
    Ok(Json(CredentialCreateResponse { data }))
}

/// `PATCH /api/credential/{credential_id}`：只更新凭据标签。
pub async fn update_credential(
    State(kernel): State<Kernel>,
    Path(credential_id): Path<CredentialId>,
    body: Result<Json<CredentialLabelRequest>, JsonRejection>,
) -> Result<StatusCode, ApiError> {
    let request = parse_json(body)?;
    kernel
        .update_credential(
            credential_id,
            CredentialUpdate {
                label: Some(request.label),
                value: None,
            },
        )
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /api/credential/{credential_id}/activate`：激活凭据。
pub async fn activate_credential(
    State(kernel): State<Kernel>,
    Path(credential_id): Path<CredentialId>,
) -> Result<StatusCode, ApiError> {
    kernel.activate_credential(credential_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `DELETE /api/credential/{credential_id}`：删除凭据。
pub async fn delete_credential(
    State(kernel): State<Kernel>,
    Path(credential_id): Path<CredentialId>,
) -> Result<StatusCode, ApiError> {
    kernel.delete_credential(credential_id).await?;
    Ok(StatusCode::NO_CONTENT)
}
