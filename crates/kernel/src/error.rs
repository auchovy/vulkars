// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use protocol::id::{CredentialId, PermissionId, SessionId};
use protocol::model::ProviderId;

/// provider 失败的分类，供重试策略与错误映射判断。
#[derive(Clone, Debug)]
pub enum ProviderFailureKind {
    /// 上游返回了非 2xx 状态。
    Status {
        status: u16,
        retry_after_ms: Option<u64>,
        should_retry: Option<bool>,
    },
    /// 网络或传输层失败。
    Transport {
        timeout: bool,
        not_sent: bool,
        code: Option<String>,
    },
    /// 上游响应无法解析（流分块损坏等）。
    Protocol,
}

/// 一次 provider 调用失败的详情。
#[derive(Clone, Debug)]
pub struct ProviderFailure {
    pub(crate) message: String,
    pub(crate) kind: ProviderFailureKind,
}

impl ProviderFailure {
    pub(crate) fn status(
        status: u16,
        retry_after_ms: Option<u64>,
        should_retry: Option<bool>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            message: message.into(),
            kind: ProviderFailureKind::Status {
                status,
                retry_after_ms,
                should_retry,
            },
        }
    }

    pub(crate) fn transport(
        timeout: bool,
        not_sent: bool,
        code: Option<String>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            message: message.into(),
            kind: ProviderFailureKind::Transport {
                timeout,
                not_sent,
                code,
            },
        }
    }

    pub(crate) fn protocol(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            kind: ProviderFailureKind::Protocol,
        }
    }
}

/// 内核及其 API 的错误。
#[derive(Debug, thiserror::Error)]
pub enum KernelError {
    #[error("session not found: {0}")]
    SessionNotFound(SessionId),
    #[error("session is archived: {0}")]
    SessionArchived(SessionId),
    #[error("agent not found: {0}")]
    AgentNotFound(String),
    #[error("command not found: {0}")]
    CommandNotFound(String),
    #[error("turn already in progress for session: {0}")]
    TurnInProgress(SessionId),
    #[error("model is not configured")]
    ModelNotConfigured,
    #[error("provider is not configured: {0}")]
    ProviderNotConfigured(ProviderId),
    #[error("Provider not found: {0}")]
    ProviderNotFound(ProviderId),
    #[error("Model not found: {0}/{1}")]
    ModelNotFound(ProviderId, String),
    #[error("Variant unavailable for {provider}/{model}: {variant}")]
    VariantUnavailable {
        provider: ProviderId,
        model: String,
        variant: String,
    },
    #[error("permission request not found: {0}")]
    PermissionNotFound(PermissionId),
    #[error("saved permission not found: {0}")]
    PermissionSavedNotFound(String),
    #[error("saved permission already allows {action} for {resource}")]
    PermissionSavedConflict { action: String, resource: String },
    #[error("Credential already exists: {0}")]
    CredentialExists(CredentialId),
    #[error("provider error: {}", .0.message)]
    Provider(ProviderFailure),
    #[error("{message}")]
    ProviderModels { message: String, kind: String },
    #[error("storage error: {0}")]
    Storage(String),
    #[error("kernel runtime stopped")]
    RuntimeStopped,
    #[error("kernel requires an active tokio runtime")]
    RuntimeMissing,
    #[error("invalid kernel request: {0}")]
    InvalidRequest(String),
    #[error("{message}")]
    IntegrationNotFound { message: String },
    #[error("{message}")]
    IntegrationMethodNotFound { message: String },
    #[error("{message}")]
    IntegrationAttemptNotFound { message: String },
    #[error("{message}")]
    IntegrationAuthorization { message: String },
    #[error("Authorization code is required")]
    IntegrationCodeRequired,
    #[error("{message}")]
    IntegrationPolicy { message: String },
    #[error("{message}")]
    IntegrationWellKnown { message: String },
    #[error("{message}")]
    PluginNotFound { plugin_id: String, message: String },
    #[error("{0}")]
    ServiceUnavailable(String),
}
