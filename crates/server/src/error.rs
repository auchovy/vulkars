// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 统一错误响应：把内核错误与请求解析错误映射成 `{ "error": ..., "kind"?: ... }`。

use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use kernel::KernelError;
use serde::Serialize;

/// 所有失败响应共用的 JSON 体。
#[derive(Serialize)]
struct ErrorBody {
    error: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    kind: Option<String>,
}

/// 携带状态码、消息与可选稳定分类的接口错误。
pub struct ApiError {
    status: StatusCode,
    message: String,
    kind: Option<String>,
}

impl ApiError {
    pub fn bad_request(message: impl Into<String>) -> Self {
        Self::new(StatusCode::BAD_REQUEST, message, None)
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new(StatusCode::NOT_FOUND, message, None)
    }

    pub fn unauthorized(message: impl Into<String>) -> Self {
        Self::new(StatusCode::UNAUTHORIZED, message, None)
    }

    pub fn internal(message: impl Into<String>) -> Self {
        Self::new(StatusCode::INTERNAL_SERVER_ERROR, message, None)
    }

    fn new(status: StatusCode, message: impl Into<String>, kind: Option<String>) -> Self {
        Self {
            status,
            message: message.into(),
            kind,
        }
    }
}

impl From<KernelError> for ApiError {
    fn from(error: KernelError) -> Self {
        let status = match &error {
            KernelError::SessionNotFound(_)
            | KernelError::PermissionNotFound(_)
            | KernelError::PermissionSavedNotFound(_)
            | KernelError::ProviderNotFound(_)
            | KernelError::AgentNotFound(_)
            | KernelError::CommandNotFound(_)
            | KernelError::PluginNotFound { .. } => StatusCode::NOT_FOUND,
            KernelError::TurnInProgress(_)
            | KernelError::CredentialExists(_)
            | KernelError::PermissionSavedConflict { .. }
            | KernelError::SessionArchived(_) => StatusCode::CONFLICT,
            KernelError::ModelNotConfigured
            | KernelError::ProviderNotConfigured(_)
            | KernelError::ModelNotFound(_, _)
            | KernelError::VariantUnavailable { .. }
            | KernelError::ProviderModels { .. }
            | KernelError::InvalidRequest(_) => StatusCode::BAD_REQUEST,
            KernelError::Provider(_) => StatusCode::BAD_GATEWAY,
            KernelError::ServiceUnavailable(_) => StatusCode::SERVICE_UNAVAILABLE,
            _ => StatusCode::INTERNAL_SERVER_ERROR,
        };
        let kind = match &error {
            KernelError::ProviderModels { kind, .. } => Some(kind.clone()),
            _ => None,
        };
        Self::new(status, error.to_string(), kind)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let body = Json(ErrorBody {
            error: self.message,
            kind: self.kind,
        });
        (self.status, body).into_response()
    }
}
