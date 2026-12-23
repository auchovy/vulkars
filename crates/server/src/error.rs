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
        let (status, kind) = match &error {
            KernelError::SessionNotFound(_)
            | KernelError::PermissionNotFound(_)
            | KernelError::FormNotFound(_)
            | KernelError::PermissionSavedNotFound(_)
            | KernelError::ProviderNotFound(_)
            | KernelError::AgentNotFound(_)
            | KernelError::CommandNotFound(_)
            | KernelError::PluginNotFound { .. }
            | KernelError::IntegrationNotFound { .. }
            | KernelError::IntegrationMethodNotFound { .. }
            | KernelError::IntegrationAttemptNotFound { .. } => (StatusCode::NOT_FOUND, None),
            KernelError::TurnInProgress(_)
            | KernelError::FormAlreadySettled(_)
            | KernelError::FormAlreadyExists(_)
            | KernelError::CredentialExists(_)
            | KernelError::PermissionSavedConflict { .. }
            | KernelError::SessionArchived(_) => (StatusCode::CONFLICT, None),
            KernelError::FormInvalidAnswer { .. }
            | KernelError::FormInvalidForm { .. }
            | KernelError::ModelNotConfigured
            | KernelError::ProviderNotConfigured(_)
            | KernelError::ModelNotFound(_, _)
            | KernelError::VariantUnavailable { .. }
            | KernelError::ProviderModels { .. }
            | KernelError::InvalidRequest(_) => (StatusCode::BAD_REQUEST, None),
            KernelError::IntegrationAuthorization { .. } => {
                (StatusCode::BAD_REQUEST, Some("integration_authorization"))
            }
            KernelError::IntegrationCodeRequired => {
                (StatusCode::BAD_REQUEST, Some("integration_code_required"))
            }
            KernelError::IntegrationPolicy { .. } => {
                (StatusCode::BAD_REQUEST, Some("integration_policy"))
            }
            KernelError::IntegrationWellKnown { .. } => {
                (StatusCode::BAD_REQUEST, Some("well_known_discovery"))
            }
            KernelError::Provider(_) => (StatusCode::BAD_GATEWAY, None),
            KernelError::ServiceUnavailable(_) => (StatusCode::SERVICE_UNAVAILABLE, None),
            _ => (StatusCode::INTERNAL_SERVER_ERROR, None),
        };
        let kind = match &error {
            KernelError::ProviderModels { kind, .. } => Some(kind.clone()),
            _ => kind.map(str::to_owned),
        };
        let message = match &error {
            KernelError::IntegrationAuthorization { message } if message.trim().is_empty() => {
                "Authentication failed".to_owned()
            }
            _ => error.to_string(),
        };
        Self::new(status, message, kind)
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
