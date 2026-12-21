// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 权限域端点：挂起请求的列表/查询/创建/答复与已保存允许规则。

use axum::Json;
use axum::extract::rejection::{JsonRejection, QueryRejection};
use axum::extract::{Path, Query, RawQuery, State};
use axum::http::{HeaderMap, StatusCode};
use kernel::Kernel;
use protocol::id::{PermissionId, SessionId};
use protocol::location::LocationResponse;
use protocol::permission::{
    PermissionAskRequest, PermissionAskResponse, PermissionReplyRequest,
    PermissionRequest, PermissionSavedInfo, PermissionSavedUpdate,
};
use serde::{Deserialize, Serialize};

use super::{parse_json, parse_query};
use crate::error::ApiError;
use crate::location;

#[derive(Serialize)]
pub struct DataResponse<T> {
    pub data: T,
}

#[derive(Deserialize)]
pub(crate) struct SavedQuery {
    #[serde(rename = "projectID")]
    project_id: Option<String>,
}

/// `GET /api/permission/request`：列出全部挂起权限请求。
pub async fn list_permission_requests(
    State(kernel): State<Kernel>,
    headers: HeaderMap,
    raw_query: RawQuery,
) -> Result<Json<LocationResponse<Vec<PermissionRequest>>>, ApiError> {
    let directory = location::request_directory(&headers, raw_query.0.as_deref());
    let data = kernel.list_permission_requests().await?;
    Ok(Json(location::response(directory, data)))
}

/// `GET /api/session/{session_id}/permission`：列出会话的挂起请求。
pub async fn list_session_permissions(
    State(kernel): State<Kernel>,
    Path(session_id): Path<SessionId>,
) -> Result<Json<DataResponse<Vec<PermissionRequest>>>, ApiError> {
    let data = kernel.list_session_permissions(session_id).await?;
    Ok(Json(DataResponse { data }))
}

/// `GET /api/session/{session_id}/permission/{request_id}`：读取单条挂起请求。
pub async fn get_session_permission(
    State(kernel): State<Kernel>,
    Path((session_id, request_id)): Path<(SessionId, PermissionId)>,
) -> Result<Json<DataResponse<PermissionRequest>>, ApiError> {
    let data = kernel
        .get_session_permission(session_id, request_id)
        .await?;
    Ok(Json(DataResponse { data }))
}

/// `POST /api/session/{session_id}/permission`：评估并创建权限请求。
pub async fn create_session_permission(
    State(kernel): State<Kernel>,
    Path(session_id): Path<SessionId>,
    body: Result<Json<PermissionAskRequest>, JsonRejection>,
) -> Result<Json<DataResponse<PermissionAskResponse>>, ApiError> {
    let request = parse_json(body)?;
    let data = kernel.ask_permission(session_id, request).await?;
    Ok(Json(DataResponse { data }))
}

/// `POST /api/session/{session_id}/permission/{request_id}/reply`：答复权限请求。
pub async fn reply_permission(
    State(kernel): State<Kernel>,
    Path((session_id, request_id)): Path<(SessionId, PermissionId)>,
    body: Result<Json<PermissionReplyRequest>, JsonRejection>,
) -> Result<StatusCode, ApiError> {
    let request = parse_json(body)?;
    kernel
        .resolve_permission(
            session_id,
            request_id,
            request.decision,
            request.message,
        )
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `GET /api/permission/saved`：列出已保存的允许规则。
pub async fn list_saved_permissions(
    State(kernel): State<Kernel>,
    query: Result<Query<SavedQuery>, QueryRejection>,
) -> Result<Json<DataResponse<Vec<PermissionSavedInfo>>>, ApiError> {
    let SavedQuery { project_id } = parse_query(query)?;
    let data = kernel.list_saved_permissions(project_id).await?;
    Ok(Json(DataResponse { data }))
}

/// `PATCH /api/permission/saved/{id}`：修改已保存规则；重复返回 409。
pub async fn update_saved_permission(
    State(kernel): State<Kernel>,
    Path(id): Path<String>,
    body: Result<Json<PermissionSavedUpdate>, JsonRejection>,
) -> Result<Json<DataResponse<PermissionSavedInfo>>, ApiError> {
    let update = parse_json(body)?;
    let data = kernel.update_saved_permission(id, update).await?;
    Ok(Json(DataResponse { data }))
}

/// `DELETE /api/permission/saved/{id}`：删除已保存规则。
pub async fn remove_saved_permission(
    State(kernel): State<Kernel>,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    kernel.remove_saved_permission(id).await?;
    Ok(StatusCode::NO_CONTENT)
}
