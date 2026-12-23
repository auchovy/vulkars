// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use protocol::command::{CommandInfo, CommandRequest};
use protocol::config::{ConfigEntry, ConfigPatch, ShellOption};
use protocol::credential::{CredentialCreateInput, CredentialEntry, CredentialUpdate};
use protocol::diff::FileDiffInfo;
use protocol::form::{FormAnswer, FormCreateRequest, FormDetail, FormInfo};
use protocol::id::{CredentialId, FormId, MessageId, PermissionId, PluginId, SessionId};
use protocol::queue::{QueueDelivery, QueueInfo};
use protocol::integration::{
    CommandConnectInput, ExternalConnectInput, IntegrationAttempt, IntegrationAttemptStatus,
    IntegrationCommandAttempt, IntegrationCommandAttemptStatus, IntegrationInfo, KeyConnectInput,
    OAuthCompleteInput, OAuthConnectInput,
};
use protocol::message::{Message, SessionMessagesQuery, SessionMessagesResponse};
use protocol::model::{ModelInfo, ProviderId, ProviderInfo};
use protocol::permission::{
    PermissionAskRequest, PermissionAskResponse, PermissionReply, PermissionRequest,
    PermissionSavedInfo, PermissionSavedUpdate,
};
use protocol::plugin::{
    GuiBundle, InboxPublish, InboxPublishResponse, InboxRecord, PluginBundleRequest,
    PluginCheckRequest, PluginIdResponse, PluginInfo, PluginInstallResponse, PluginLocalEntry,
    PluginReadmeResponse, PluginUninstallResponse,
};
use protocol::provider::{ProviderModelsEntry, ProviderModelsInput};
use protocol::session::{
    SessionAgentRequest, SessionCompactionRequest, SessionCreateRequest, SessionInfo,
    SessionLogEntry, SessionModelRequest, SessionPromptRequest, SessionSnapshot,
    SessionUpdateRequest,
};
use tokio::sync::oneshot;

use crate::error::KernelError;

pub(crate) type Reply<T> = oneshot::Sender<Result<T, KernelError>>;

/// 外部进入内核的命令；只有这一组入口能触发 AI 活动。
pub(crate) enum Command {
    CreateSession {
        request: SessionCreateRequest,
        reply: Reply<SessionInfo>,
    },
    ListSessions {
        reply: Reply<Vec<SessionInfo>>,
    },
    GetSession {
        session_id: SessionId,
        reply: Reply<SessionSnapshot>,
    },
    UpdateSession {
        session_id: SessionId,
        update: SessionUpdateRequest,
        reply: Reply<()>,
    },
    SwitchAgent {
        session_id: SessionId,
        request: SessionAgentRequest,
        reply: Reply<()>,
    },
    SwitchModel {
        session_id: SessionId,
        request: SessionModelRequest,
        reply: Reply<()>,
    },
    SessionContext {
        session_id: SessionId,
        reply: Reply<Vec<Message>>,
    },
    SessionLog {
        session_id: SessionId,
        after: i64,
        reply: Reply<Vec<SessionLogEntry>>,
    },
    SessionDiff {
        session_id: SessionId,
        from: Option<MessageId>,
        to: Option<MessageId>,
        reply: Reply<Vec<FileDiffInfo>>,
    },
    SessionMessages {
        session_id: SessionId,
        query: SessionMessagesQuery,
        reply: Reply<SessionMessagesResponse>,
    },
    SubmitPrompt {
        session_id: SessionId,
        request: SessionPromptRequest,
        reply: Reply<()>,
    },
    CancelTurn {
        session_id: SessionId,
        reply: Reply<()>,
    },
    CompactSession {
        session_id: SessionId,
        request: SessionCompactionRequest,
        reply: Reply<QueueInfo>,
    },
    ListQueue {
        session_id: SessionId,
        reply: Reply<Vec<QueueInfo>>,
    },
    CancelQueue {
        session_id: SessionId,
        queue_id: MessageId,
        reply: Reply<()>,
    },
    UpdateQueue {
        session_id: SessionId,
        queue_id: MessageId,
        delivery: QueueDelivery,
        reply: Reply<()>,
    },
    ListForms {
        session_id: Option<SessionId>,
        reply: Reply<Vec<FormInfo>>,
    },
    GetForm {
        session_id: SessionId,
        form_id: FormId,
        reply: Reply<FormDetail>,
    },
    CreateForm {
        session_id: SessionId,
        request: FormCreateRequest,
        reply: Reply<FormInfo>,
    },
    ReplyForm {
        session_id: SessionId,
        form_id: FormId,
        answer: FormAnswer,
        reply: Reply<()>,
    },
    CancelForm {
        session_id: SessionId,
        form_id: FormId,
        message: Option<String>,
        reply: Reply<()>,
    },
    RunCommand {
        session_id: SessionId,
        request: CommandRequest,
        reply: Reply<()>,
    },
    ListAgents {
        reply: Reply<Vec<protocol::agent::AgentInfo>>,
    },
    GetAgent {
        agent_id: String,
        reply: Reply<protocol::agent::AgentInfo>,
    },
    ListCommands {
        reply: Reply<Vec<CommandInfo>>,
    },
    ListPermissionRequests {
        reply: Reply<Vec<PermissionRequest>>,
    },
    ListSessionPermissions {
        session_id: SessionId,
        reply: Reply<Vec<PermissionRequest>>,
    },
    GetSessionPermission {
        session_id: SessionId,
        request_id: PermissionId,
        reply: Reply<PermissionRequest>,
    },
    AskPermission {
        session_id: SessionId,
        request: PermissionAskRequest,
        reply: Reply<PermissionAskResponse>,
    },
    ResolvePermission {
        session_id: SessionId,
        request_id: PermissionId,
        decision: PermissionReply,
        message: Option<String>,
        reply: Reply<()>,
    },
    ListSavedPermissions {
        project_id: Option<String>,
        reply: Reply<Vec<PermissionSavedInfo>>,
    },
    UpdateSavedPermission {
        id: String,
        update: PermissionSavedUpdate,
        reply: Reply<PermissionSavedInfo>,
    },
    RemoveSavedPermission {
        id: String,
        reply: Reply<()>,
    },
    GetConfig {
        reply: Reply<Vec<ConfigEntry>>,
    },
    UpdateConfig {
        patch: ConfigPatch,
        reply: Reply<bool>,
    },
    ListShells {
        reply: Reply<Vec<ShellOption>>,
    },
    ListProviders {
        reply: Reply<Vec<ProviderInfo>>,
    },
    GetProvider {
        provider_id: ProviderId,
        reply: Reply<ProviderInfo>,
    },
    ListProviderModels {
        input: ProviderModelsInput,
        reply: Reply<Vec<ProviderModelsEntry>>,
    },
    ListModels {
        types: Option<Vec<String>>,
        reply: Reply<Vec<ModelInfo>>,
    },
    DefaultModel {
        reply: Reply<Option<ModelInfo>>,
    },
    ListCredentials {
        reply: Reply<Vec<CredentialEntry>>,
    },
    CreateCredential {
        input: CredentialCreateInput,
        reply: Reply<CredentialEntry>,
    },
    UpdateCredential {
        id: CredentialId,
        update: CredentialUpdate,
        reply: Reply<()>,
    },
    ActivateCredential {
        id: CredentialId,
        reply: Reply<()>,
    },
    DeleteCredential {
        id: CredentialId,
        reply: Reply<()>,
    },
    ListIntegrations {
        reply: Reply<Vec<IntegrationInfo>>,
    },
    GetIntegration {
        integration_id: String,
        reply: Reply<IntegrationInfo>,
    },
    ConnectIntegrationKey {
        integration_id: String,
        input: KeyConnectInput,
        reply: Reply<()>,
    },
    ConnectIntegrationExternal {
        integration_id: String,
        input: ExternalConnectInput,
        reply: Reply<()>,
    },
    ConnectIntegrationOAuth {
        integration_id: String,
        input: OAuthConnectInput,
        reply: Reply<IntegrationAttempt>,
    },
    OAuthAttemptStatus {
        integration_id: String,
        attempt_id: String,
        reply: Reply<IntegrationAttemptStatus>,
    },
    CompleteOAuthAttempt {
        integration_id: String,
        attempt_id: String,
        input: OAuthCompleteInput,
        reply: Reply<()>,
    },
    CancelOAuthAttempt {
        integration_id: String,
        attempt_id: String,
        reply: Reply<()>,
    },
    ConnectIntegrationCommand {
        integration_id: String,
        input: CommandConnectInput,
        reply: Reply<IntegrationCommandAttempt>,
    },
    CommandAttemptStatus {
        integration_id: String,
        attempt_id: String,
        reply: Reply<IntegrationCommandAttemptStatus>,
    },
    CancelCommandAttempt {
        integration_id: String,
        attempt_id: String,
        reply: Reply<()>,
    },
    AddIntegrationWellKnown {
        url: String,
        reply: Reply<()>,
    },
    ListPlugins {
        reply: Reply<Vec<PluginInfo>>,
    },
    GetPluginGui {
        id: PluginId,
        reply: Reply<GuiBundle>,
    },
    CheckPlugins {
        request: PluginCheckRequest,
        reply: Reply<Vec<PluginInfo>>,
    },
    UpdatePlugins {
        targets: Vec<String>,
        reply: Reply<()>,
    },
    LocalPlugins {
        reply: Reply<Vec<PluginLocalEntry>>,
    },
    CatalogPlugins {
        reply: Reply<Vec<PluginLocalEntry>>,
    },
    PluginReadme {
        id: PluginId,
        version: Option<String>,
        reply: Reply<PluginReadmeResponse>,
    },
    InstallPlugin {
        request: PluginBundleRequest,
        reply: Reply<PluginInstallResponse>,
    },
    UninstallPlugin {
        id: PluginId,
        reply: Reply<PluginUninstallResponse>,
    },
    ReloadPlugin {
        id: PluginId,
        reply: Reply<PluginIdResponse>,
    },
    RuntimeRetry {
        id: PluginId,
        reply: Reply<PluginIdResponse>,
    },
    PluginInboxList {
        reply: Reply<Vec<InboxRecord>>,
    },
    PluginInboxPublish {
        payload: InboxPublish,
        reply: Reply<InboxPublishResponse>,
    },
    PluginInboxMark {
        id: String,
        reply: Reply<()>,
    },
    PluginInboxDelete {
        id: String,
        reply: Reply<()>,
    },
}
