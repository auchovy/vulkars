// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use protocol::id::{CredentialId, FormId, PermissionId, SessionId};
use protocol::model::ProviderId;

pub use ai::{ProviderFailure, ProviderFailureKind};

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
    #[error("Form not found: {0}")]
    FormNotFound(FormId),
    #[error("Form already settled: {0}")]
    FormAlreadySettled(FormId),
    #[error("Form already exists: {0}")]
    FormAlreadyExists(FormId),
    #[error("{message}")]
    FormInvalidAnswer { id: FormId, message: String },
    #[error("{message}")]
    FormInvalidForm { message: String },
    #[error("saved permission not found: {0}")]
    PermissionSavedNotFound(String),
    #[error("saved permission already allows {action} for {resource}")]
    PermissionSavedConflict { action: String, resource: String },
    #[error("Credential already exists: {0}")]
    CredentialExists(CredentialId),
    #[error("provider error: {0}")]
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

impl KernelError {
    /// 按 `ai` 的标准失败分类解析模型探测失败，生成供客户端本地化的稳定分类。
    pub(crate) fn provider_models(failure: ProviderFailure) -> Self {
        let kind = match &failure.kind {
            ProviderFailureKind::Status {
                status: 401 | 403, ..
            } => "provider.models.auth",
            ProviderFailureKind::Status { status: 404, .. } => "provider.models.address",
            ProviderFailureKind::Transport { timeout: true, .. } => "provider.models.timeout",
            ProviderFailureKind::Transport { timeout: false, .. } => "provider.models.connection",
            _ => "provider.models",
        };
        Self::ProviderModels {
            message: failure.message,
            kind: kind.to_owned(),
        }
    }
}
