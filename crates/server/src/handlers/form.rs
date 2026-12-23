// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 表单域端点：会话表单的列表/创建/查询/答复/取消与全局列表。

use axum::Json;
use axum::extract::rejection::{JsonRejection, QueryRejection};
use axum::extract::{Path, Query, RawQuery, State};
use axum::http::{HeaderMap, StatusCode};
use kernel::Kernel;
use protocol::form::{FormCreateRequest, FormDetail, FormInfo, FormReplyRequest};
use protocol::id::{FormId, SessionId};
use protocol::location::LocationResponse;
use serde::Deserialize;

use super::parse_json;
use super::permission::DataResponse;
use crate::error::ApiError;
use crate::location;

#[derive(Deserialize)]
pub(crate) struct CancelQuery {
    message: Option<String>,
}

/// `GET /api/form`：列出全部等待中的表单。
pub async fn list_forms(
    State(kernel): State<Kernel>,
    headers: HeaderMap,
    raw_query: RawQuery,
) -> Result<Json<LocationResponse<Vec<FormInfo>>>, ApiError> {
    let directory = location::request_directory(&headers, raw_query.0.as_deref());
    let data = kernel.list_forms(None).await?;
    Ok(Json(location::response(directory, data)))
}

/// `GET /api/session/{session_id}/form`：列出会话等待中的表单。
pub async fn list_session_forms(
    State(kernel): State<Kernel>,
    Path(session_id): Path<SessionId>,
) -> Result<Json<DataResponse<Vec<FormInfo>>>, ApiError> {
    let data = kernel.list_forms(Some(session_id)).await?;
    Ok(Json(DataResponse { data }))
}

/// `POST /api/session/{session_id}/form`：创建外部表单。
pub async fn create_session_form(
    State(kernel): State<Kernel>,
    Path(session_id): Path<SessionId>,
    body: Result<Json<FormCreateRequest>, JsonRejection>,
) -> Result<Json<DataResponse<FormInfo>>, ApiError> {
    let request = parse_json(body)?;
    let data = kernel.create_form(session_id, request).await?;
    Ok(Json(DataResponse { data }))
}

/// `GET /api/session/{session_id}/form/{form_id}`：读取表单定义与状态。
pub async fn get_session_form(
    State(kernel): State<Kernel>,
    Path((session_id, form_id)): Path<(SessionId, FormId)>,
) -> Result<Json<DataResponse<FormDetail>>, ApiError> {
    let data = kernel.get_form(session_id, form_id).await?;
    Ok(Json(DataResponse { data }))
}

/// `POST /api/session/{session_id}/form/{form_id}/reply`：答复表单。
pub async fn reply_session_form(
    State(kernel): State<Kernel>,
    Path((session_id, form_id)): Path<(SessionId, FormId)>,
    body: Result<Json<FormReplyRequest>, JsonRejection>,
) -> Result<StatusCode, ApiError> {
    let request = parse_json(body)?;
    kernel.reply_form(session_id, form_id, request.answer).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `DELETE /api/session/{session_id}/form/{form_id}`：取消表单。
pub async fn cancel_session_form(
    State(kernel): State<Kernel>,
    Path((session_id, form_id)): Path<(SessionId, FormId)>,
    query: Result<Query<CancelQuery>, QueryRejection>,
) -> Result<StatusCode, ApiError> {
    let CancelQuery { message } = super::parse_query(query)?;
    kernel.cancel_form(session_id, form_id, message).await?;
    Ok(StatusCode::NO_CONTENT)
}
