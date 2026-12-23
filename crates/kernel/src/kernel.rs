// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 内核对外句柄。外部只能通过这里提交命令和订阅事件。

use protocol::command::{CommandInfo, CommandRequest};
use protocol::config::{ConfigEntry, ConfigPatch, ShellOption};
use protocol::credential::{CredentialCreateInput, CredentialEntry, CredentialUpdate};
use protocol::diff::FileDiffInfo;
use protocol::event::Event;
use protocol::form::{FormAnswer, FormCreateRequest, FormDetail, FormInfo};
use protocol::id::{CredentialId, FormId, MessageId, PermissionId, PluginId, SessionId};
use protocol::queue::{QueueDelivery, QueueInfo};
use protocol::integration::{
    CommandConnectInput, ExternalConnectInput, IntegrationAttempt, IntegrationAttemptStatus,
    IntegrationCommandAttempt, IntegrationCommandAttemptStatus, IntegrationInfo, KeyConnectInput,
    OAuthCompleteInput, OAuthConnectInput,
};
use protocol::message::{Message, SessionMessagesQuery, SessionMessagesResponse};
use protocol::model::{ModelInfo, ModelRef, ProviderId, ProviderInfo};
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
use tokio::sync::{broadcast, mpsc, oneshot};

use crate::bus::{EventBus, LogEvent};
use crate::command::Command;
use crate::config::KernelConfig;
use crate::error::KernelError;
use crate::runtime;

/// 克隆后共享同一个内核实例。
#[derive(Clone)]
pub struct Kernel {
    commands: mpsc::UnboundedSender<Command>,
    bus: EventBus,
}

impl Kernel {
    /// 在已有 tokio 运行时中启动内核任务。
    pub async fn new(config: KernelConfig) -> Result<Self, KernelError> {
        runtime::start(config)
    }

    pub(crate) fn from_parts(commands: mpsc::UnboundedSender<Command>, bus: EventBus) -> Self {
        Self { commands, bus }
    }

    /// 订阅内核广播事件；订阅之后产生的事件都会进入返回的 receiver。
    pub fn subscribe(&self) -> broadcast::Receiver<Event> {
        self.bus.subscribe()
    }

    /// 订阅 durable 会话日志；每条记录带所属会话 id。
    pub fn subscribe_log(&self) -> broadcast::Receiver<LogEvent> {
        self.bus.subscribe_log()
    }

    /// 创建只有标题的会话（旧调用方兼容入口）。
    pub async fn create_session(&self, title: Option<String>) -> Result<SessionInfo, KernelError> {
        self.create_session_with(SessionCreateRequest {
            title,
            ..SessionCreateRequest::default()
        })
        .await
    }

    /// `POST /api/session`：按完整请求创建会话。
    pub async fn create_session_with(
        &self,
        request: SessionCreateRequest,
    ) -> Result<SessionInfo, KernelError> {
        self.request(|reply| Command::CreateSession { request, reply })
            .await
    }

    pub async fn list_sessions(&self) -> Result<Vec<SessionInfo>, KernelError> {
        self.request(|reply| Command::ListSessions { reply }).await
    }

    pub async fn get_session(&self, session_id: SessionId) -> Result<SessionSnapshot, KernelError> {
        self.request(|reply| Command::GetSession { session_id, reply })
            .await
    }

    /// `PATCH /api/session/:sessionID`：更新会话属性。
    pub async fn update_session(
        &self,
        session_id: SessionId,
        update: SessionUpdateRequest,
    ) -> Result<(), KernelError> {
        self.request(|reply| Command::UpdateSession {
            session_id,
            update,
            reply,
        })
        .await
    }

    /// `POST /api/session/:sessionID/agent`：切换会话代理。
    pub async fn switch_agent(
        &self,
        session_id: SessionId,
        agent: impl Into<String>,
    ) -> Result<(), KernelError> {
        let request = SessionAgentRequest {
            agent: agent.into(),
        };
        self.request(|reply| Command::SwitchAgent {
            session_id,
            request,
            reply,
        })
        .await
    }

    /// `POST /api/session/:sessionID/model`：切换会话模型。
    pub async fn switch_model(
        &self,
        session_id: SessionId,
        model: ModelRef,
    ) -> Result<(), KernelError> {
        let request = SessionModelRequest { model };
        self.request(|reply| Command::SwitchModel {
            session_id,
            request,
            reply,
        })
        .await
    }

    /// `GET /api/session/:sessionID/context`：压缩 checkpoint 之后的有效上下文。
    pub async fn session_context(
        &self,
        session_id: SessionId,
    ) -> Result<Vec<Message>, KernelError> {
        self.request(|reply| Command::SessionContext { session_id, reply })
            .await
    }

    /// `GET /api/experimental/session/:sessionID/log` 的事件回放部分。
    pub async fn session_log(
        &self,
        session_id: SessionId,
        after: i64,
    ) -> Result<Vec<SessionLogEntry>, KernelError> {
        self.request(|reply| Command::SessionLog {
            session_id,
            after,
            reply,
        })
        .await
    }

    /// `GET /api/session/:sessionID/diff`：回合文件差异。
    pub async fn session_diff(
        &self,
        session_id: SessionId,
        from: Option<MessageId>,
        to: Option<MessageId>,
    ) -> Result<Vec<FileDiffInfo>, KernelError> {
        self.request(|reply| Command::SessionDiff {
            session_id,
            from,
            to,
            reply,
        })
        .await
    }

    /// `GET /api/session/:sessionID/message`：分页读取会话消息。
    pub async fn session_messages(
        &self,
        session_id: SessionId,
        query: SessionMessagesQuery,
    ) -> Result<SessionMessagesResponse, KernelError> {
        self.request(|reply| Command::SessionMessages {
            session_id,
            query,
            reply,
        })
        .await
    }

    /// 提交一轮用户提示词；回合在后台执行，结果通过事件流返回。
    pub async fn submit_prompt(
        &self,
        session_id: SessionId,
        text: String,
    ) -> Result<(), KernelError> {
        self.submit_prompt_request(
            session_id,
            SessionPromptRequest {
                text,
                ..SessionPromptRequest::default()
            },
        )
        .await
    }

    /// `POST /api/session/:sessionID/prompt`：带附件与投递选项的提示词提交。
    pub async fn submit_prompt_request(
        &self,
        session_id: SessionId,
        request: SessionPromptRequest,
    ) -> Result<(), KernelError> {
        self.request(|reply| Command::SubmitPrompt {
            session_id,
            request,
            reply,
        })
        .await
    }

    /// 中断会话当前进行中的回合；没有进行中的回合时幂等成功。
    pub async fn cancel_turn(&self, session_id: SessionId) -> Result<(), KernelError> {
        self.request(|reply| Command::CancelTurn { session_id, reply })
            .await
    }

    /// `POST /api/session/:sessionID/compact`：请求压缩当前会话历史。
    pub async fn compact_session(
        &self,
        session_id: SessionId,
        request: SessionCompactionRequest,
    ) -> Result<QueueInfo, KernelError> {
        self.request(|reply| Command::CompactSession {
            session_id,
            request,
            reply,
        })
        .await
    }

    /// `GET /api/session/:sessionID/queue`：待办输入队列。
    pub async fn list_queue(&self, session_id: SessionId) -> Result<Vec<QueueInfo>, KernelError> {
        self.request(|reply| Command::ListQueue { session_id, reply })
            .await
    }

    /// `DELETE /api/session/:sessionID/queue/:queueID`：取消尚未投递的条目。
    pub async fn cancel_queue(
        &self,
        session_id: SessionId,
        queue_id: MessageId,
    ) -> Result<(), KernelError> {
        self.request(|reply| Command::CancelQueue {
            session_id,
            queue_id,
            reply,
        })
        .await
    }

    /// `PATCH /api/session/:sessionID/queue/:queueID`：修改条目投递方式。
    pub async fn update_queue(
        &self,
        session_id: SessionId,
        queue_id: MessageId,
        delivery: QueueDelivery,
    ) -> Result<(), KernelError> {
        self.request(|reply| Command::UpdateQueue {
            session_id,
            queue_id,
            delivery,
            reply,
        })
        .await
    }

    /// `GET /api/form` / `GET /api/session/:sessionID/form`：列出等待中的表单。
    pub async fn list_forms(
        &self,
        session_id: Option<SessionId>,
    ) -> Result<Vec<FormInfo>, KernelError> {
        self.request(|reply| Command::ListForms { session_id, reply })
            .await
    }

    /// `GET /api/session/:sessionID/form/:formID`：读取表单定义与状态。
    pub async fn get_form(
        &self,
        session_id: SessionId,
        form_id: FormId,
    ) -> Result<FormDetail, KernelError> {
        self.request(|reply| Command::GetForm {
            session_id,
            form_id,
            reply,
        })
        .await
    }

    /// `POST /api/session/:sessionID/form`：创建外部表单。
    pub async fn create_form(
        &self,
        session_id: SessionId,
        request: FormCreateRequest,
    ) -> Result<FormInfo, KernelError> {
        self.request(|reply| Command::CreateForm {
            session_id,
            request,
            reply,
        })
        .await
    }

    /// `POST /api/session/:sessionID/form/:formID/reply`：答复表单。
    pub async fn reply_form(
        &self,
        session_id: SessionId,
        form_id: FormId,
        answer: FormAnswer,
    ) -> Result<(), KernelError> {
        self.request(|reply| Command::ReplyForm {
            session_id,
            form_id,
            answer,
            reply,
        })
        .await
    }

    /// `DELETE /api/session/:sessionID/form/:formID`：取消表单。
    pub async fn cancel_form(
        &self,
        session_id: SessionId,
        form_id: FormId,
        message: Option<String>,
    ) -> Result<(), KernelError> {
        self.request(|reply| Command::CancelForm {
            session_id,
            form_id,
            message,
            reply,
        })
        .await
    }

    /// `POST /api/session/:sessionID/command`：执行斜杠命令。
    pub async fn run_command(
        &self,
        session_id: SessionId,
        request: CommandRequest,
    ) -> Result<(), KernelError> {
        self.request(|reply| Command::RunCommand {
            session_id,
            request,
            reply,
        })
        .await
    }

    /// `GET /api/agent`：列出可用代理。
    pub async fn list_agents(&self) -> Result<Vec<protocol::agent::AgentInfo>, KernelError> {
        self.request(|reply| Command::ListAgents { reply }).await
    }

    /// `GET /api/agent/:agentID`：读取单个代理。
    pub async fn get_agent(
        &self,
        agent_id: impl Into<String>,
    ) -> Result<protocol::agent::AgentInfo, KernelError> {
        let agent_id = agent_id.into();
        self.request(|reply| Command::GetAgent { agent_id, reply })
            .await
    }

    /// `GET /api/command`：列出可用斜杠命令。
    pub async fn list_commands(&self) -> Result<Vec<CommandInfo>, KernelError> {
        self.request(|reply| Command::ListCommands { reply }).await
    }

    /// `GET /api/permission/request`：列出全部挂起权限请求。
    pub async fn list_permission_requests(&self) -> Result<Vec<PermissionRequest>, KernelError> {
        self.request(|reply| Command::ListPermissionRequests { reply })
            .await
    }

    /// `GET /api/session/:sessionID/permission`：列出会话的挂起请求。
    pub async fn list_session_permissions(
        &self,
        session_id: SessionId,
    ) -> Result<Vec<PermissionRequest>, KernelError> {
        self.request(|reply| Command::ListSessionPermissions { session_id, reply })
            .await
    }

    /// `GET /api/session/:sessionID/permission/:requestID`：读取单条挂起请求。
    pub async fn get_session_permission(
        &self,
        session_id: SessionId,
        request_id: PermissionId,
    ) -> Result<PermissionRequest, KernelError> {
        self.request(|reply| Command::GetSessionPermission {
            session_id,
            request_id,
            reply,
        })
        .await
    }

    /// `POST /api/session/:sessionID/permission`：评估并创建权限请求。
    pub async fn ask_permission(
        &self,
        session_id: SessionId,
        request: PermissionAskRequest,
    ) -> Result<PermissionAskResponse, KernelError> {
        self.request(|reply| Command::AskPermission {
            session_id,
            request,
            reply,
        })
        .await
    }

    /// `POST /api/session/:sessionID/permission/:requestID/reply`：答复权限请求。
    pub async fn resolve_permission(
        &self,
        session_id: SessionId,
        request_id: PermissionId,
        decision: PermissionReply,
        message: Option<String>,
    ) -> Result<(), KernelError> {
        self.request(|reply| Command::ResolvePermission {
            session_id,
            request_id,
            decision,
            message,
            reply,
        })
        .await
    }

    /// `GET /api/permission/saved`：列出已保存的允许规则。
    pub async fn list_saved_permissions(
        &self,
        project_id: Option<String>,
    ) -> Result<Vec<PermissionSavedInfo>, KernelError> {
        self.request(|reply| Command::ListSavedPermissions { project_id, reply })
            .await
    }

    /// `PATCH /api/permission/saved/:id`：修改已保存的允许规则。
    pub async fn update_saved_permission(
        &self,
        id: impl Into<String>,
        update: PermissionSavedUpdate,
    ) -> Result<PermissionSavedInfo, KernelError> {
        let id = id.into();
        self.request(|reply| Command::UpdateSavedPermission { id, update, reply })
            .await
    }

    /// `DELETE /api/permission/saved/:id`：删除已保存的允许规则。
    pub async fn remove_saved_permission(&self, id: impl Into<String>) -> Result<(), KernelError> {
        let id = id.into();
        self.request(|reply| Command::RemoveSavedPermission { id, reply })
            .await
    }

    pub async fn get_config(&self) -> Result<Vec<ConfigEntry>, KernelError> {
        self.request(|reply| Command::GetConfig { reply }).await
    }

    pub async fn update_config(&self, patch: ConfigPatch) -> Result<bool, KernelError> {
        self.request(|reply| Command::UpdateConfig { patch, reply })
            .await
    }

    pub async fn list_shells(&self) -> Result<Vec<ShellOption>, KernelError> {
        self.request(|reply| Command::ListShells { reply }).await
    }

    pub async fn list_providers(&self) -> Result<Vec<ProviderInfo>, KernelError> {
        self.request(|reply| Command::ListProviders { reply }).await
    }

    pub async fn get_provider(&self, provider_id: ProviderId) -> Result<ProviderInfo, KernelError> {
        self.request(|reply| Command::GetProvider { provider_id, reply })
            .await
    }

    pub async fn list_provider_models(
        &self,
        input: ProviderModelsInput,
    ) -> Result<Vec<ProviderModelsEntry>, KernelError> {
        self.request(|reply| Command::ListProviderModels { input, reply })
            .await
    }

    pub async fn list_models(
        &self,
        types: Option<Vec<String>>,
    ) -> Result<Vec<ModelInfo>, KernelError> {
        self.request(|reply| Command::ListModels { types, reply })
            .await
    }

    pub async fn default_model(&self) -> Result<Option<ModelInfo>, KernelError> {
        self.request(|reply| Command::DefaultModel { reply }).await
    }

    pub async fn list_credentials(&self) -> Result<Vec<CredentialEntry>, KernelError> {
        self.request(|reply| Command::ListCredentials { reply })
            .await
    }

    pub async fn create_credential(
        &self,
        input: CredentialCreateInput,
    ) -> Result<CredentialEntry, KernelError> {
        self.request(|reply| Command::CreateCredential { input, reply })
            .await
    }

    pub async fn update_credential(
        &self,
        id: CredentialId,
        update: CredentialUpdate,
    ) -> Result<(), KernelError> {
        self.request(|reply| Command::UpdateCredential { id, update, reply })
            .await
    }

    pub async fn activate_credential(&self, id: CredentialId) -> Result<(), KernelError> {
        self.request(|reply| Command::ActivateCredential { id, reply })
            .await
    }

    pub async fn delete_credential(&self, id: CredentialId) -> Result<(), KernelError> {
        self.request(|reply| Command::DeleteCredential { id, reply })
            .await
    }

    /// `GET /api/integration`：列出可见集成及其方法、连接。
    pub async fn list_integrations(&self) -> Result<Vec<IntegrationInfo>, KernelError> {
        self.request(|reply| Command::ListIntegrations { reply })
            .await
    }

    /// `GET /api/integration/{id}`：读取单个集成。
    pub async fn get_integration(
        &self,
        integration_id: impl Into<String>,
    ) -> Result<IntegrationInfo, KernelError> {
        let integration_id = integration_id.into();
        self.request(|reply| Command::GetIntegration {
            integration_id,
            reply,
        })
        .await
    }

    /// `POST /api/integration/{id}/connect/key`：保存 API 密钥凭据。
    pub async fn connect_integration_key(
        &self,
        integration_id: impl Into<String>,
        input: KeyConnectInput,
    ) -> Result<(), KernelError> {
        let integration_id = integration_id.into();
        self.request(|reply| Command::ConnectIntegrationKey {
            integration_id,
            input,
            reply,
        })
        .await
    }

    /// `POST /api/integration/{id}/connect/external`：保存外部凭据引用。
    pub async fn connect_integration_external(
        &self,
        integration_id: impl Into<String>,
        input: ExternalConnectInput,
    ) -> Result<(), KernelError> {
        let integration_id = integration_id.into();
        self.request(|reply| Command::ConnectIntegrationExternal {
            integration_id,
            input,
            reply,
        })
        .await
    }

    /// `POST /api/integration/{id}/connect/oauth`：发起 OAuth 授权尝试。
    pub async fn connect_integration_oauth(
        &self,
        integration_id: impl Into<String>,
        input: OAuthConnectInput,
    ) -> Result<IntegrationAttempt, KernelError> {
        let integration_id = integration_id.into();
        self.request(|reply| Command::ConnectIntegrationOAuth {
            integration_id,
            input,
            reply,
        })
        .await
    }

    /// `GET /api/integration/{id}/connect/oauth/{attempt}`：查询 OAuth 尝试状态。
    pub async fn oauth_attempt_status(
        &self,
        integration_id: impl Into<String>,
        attempt_id: impl Into<String>,
    ) -> Result<IntegrationAttemptStatus, KernelError> {
        let integration_id = integration_id.into();
        let attempt_id = attempt_id.into();
        self.request(|reply| Command::OAuthAttemptStatus {
            integration_id,
            attempt_id,
            reply,
        })
        .await
    }

    /// `POST /api/integration/{id}/connect/oauth/{attempt}/complete`：完成 OAuth 尝试。
    pub async fn complete_oauth_attempt(
        &self,
        integration_id: impl Into<String>,
        attempt_id: impl Into<String>,
        input: OAuthCompleteInput,
    ) -> Result<(), KernelError> {
        let integration_id = integration_id.into();
        let attempt_id = attempt_id.into();
        self.request(|reply| Command::CompleteOAuthAttempt {
            integration_id,
            attempt_id,
            input,
            reply,
        })
        .await
    }

    /// `POST /api/integration/{id}/connect/oauth/{attempt}/cancel`：取消 OAuth 尝试。
    pub async fn cancel_oauth_attempt(
        &self,
        integration_id: impl Into<String>,
        attempt_id: impl Into<String>,
    ) -> Result<(), KernelError> {
        let integration_id = integration_id.into();
        let attempt_id = attempt_id.into();
        self.request(|reply| Command::CancelOAuthAttempt {
            integration_id,
            attempt_id,
            reply,
        })
        .await
    }

    /// `POST /api/integration/{id}/connect/command`：启动命令认证尝试。
    pub async fn connect_integration_command(
        &self,
        integration_id: impl Into<String>,
        input: CommandConnectInput,
    ) -> Result<IntegrationCommandAttempt, KernelError> {
        let integration_id = integration_id.into();
        self.request(|reply| Command::ConnectIntegrationCommand {
            integration_id,
            input,
            reply,
        })
        .await
    }

    /// `GET /api/integration/{id}/connect/command/{attempt}`：查询命令尝试状态。
    pub async fn command_attempt_status(
        &self,
        integration_id: impl Into<String>,
        attempt_id: impl Into<String>,
    ) -> Result<IntegrationCommandAttemptStatus, KernelError> {
        let integration_id = integration_id.into();
        let attempt_id = attempt_id.into();
        self.request(|reply| Command::CommandAttemptStatus {
            integration_id,
            attempt_id,
            reply,
        })
        .await
    }

    /// `POST /api/integration/{id}/connect/command/{attempt}/cancel`：取消命令尝试。
    pub async fn cancel_command_attempt(
        &self,
        integration_id: impl Into<String>,
        attempt_id: impl Into<String>,
    ) -> Result<(), KernelError> {
        let integration_id = integration_id.into();
        let attempt_id = attempt_id.into();
        self.request(|reply| Command::CancelCommandAttempt {
            integration_id,
            attempt_id,
            reply,
        })
        .await
    }

    /// `POST /api/experimental/integration/wellknown`：添加 well-known 集成来源。
    pub async fn add_integration_wellknown(
        &self,
        url: impl Into<String>,
    ) -> Result<(), KernelError> {
        let url = url.into();
        self.request(|reply| Command::AddIntegrationWellKnown { url, reply })
            .await
    }

    /// `GET /api/plugin`：列出当前已安装的插件与状态。
    pub async fn list_plugins(&self) -> Result<Vec<PluginInfo>, KernelError> {
        self.request(|reply| Command::ListPlugins { reply }).await
    }

    /// `GET /api/plugin/gui`：读取插件的预构建 GUI bundle。
    pub async fn get_plugin_gui(&self, id: PluginId) -> Result<GuiBundle, KernelError> {
        self.request(|reply| Command::GetPluginGui { id, reply })
            .await
    }

    /// `POST /api/plugin/check`：检查单个或全部插件包更新。
    pub async fn check_plugins(
        &self,
        request: PluginCheckRequest,
    ) -> Result<Vec<PluginInfo>, KernelError> {
        self.request(|reply| Command::CheckPlugins { request, reply })
            .await
    }

    /// `POST /api/plugin/update`：更新插件包。
    pub async fn update_plugins(&self, targets: Vec<String>) -> Result<(), KernelError> {
        self.request(|reply| Command::UpdatePlugins { targets, reply })
            .await
    }

    /// `GET /api/experimental/plugin/local`：列出本地发现目录中的插件包。
    pub async fn local_plugins(&self) -> Result<Vec<PluginLocalEntry>, KernelError> {
        self.request(|reply| Command::LocalPlugins { reply }).await
    }

    /// `GET /api/experimental/plugin/catalog`：合并本机与注册表插件目录。
    pub async fn catalog_plugins(&self) -> Result<Vec<PluginLocalEntry>, KernelError> {
        self.request(|reply| Command::CatalogPlugins { reply })
            .await
    }

    /// `GET /api/experimental/plugin/readme`：读取注册表发布的插件 README。
    pub async fn plugin_readme(
        &self,
        id: PluginId,
        version: Option<String>,
    ) -> Result<PluginReadmeResponse, KernelError> {
        self.request(|reply| Command::PluginReadme { id, version, reply })
            .await
    }

    /// `POST /api/experimental/plugin/bundle`：安装插件包。
    pub async fn install_plugin(
        &self,
        request: PluginBundleRequest,
    ) -> Result<PluginInstallResponse, KernelError> {
        self.request(|reply| Command::InstallPlugin { request, reply })
            .await
    }

    /// `POST /api/experimental/plugin/uninstall`：卸载插件包。
    pub async fn uninstall_plugin(
        &self,
        id: PluginId,
    ) -> Result<PluginUninstallResponse, KernelError> {
        self.request(|reply| Command::UninstallPlugin { id, reply })
            .await
    }

    /// `POST /api/experimental/plugin/reload`：重试加载失败的插件。
    pub async fn reload_plugin(&self, id: PluginId) -> Result<PluginIdResponse, KernelError> {
        self.request(|reply| Command::ReloadPlugin { id, reply })
            .await
    }

    /// `POST /api/experimental/plugin/runtime/retry`：重新准备插件运行环境。
    pub async fn runtime_retry(&self, id: PluginId) -> Result<PluginIdResponse, KernelError> {
        self.request(|reply| Command::RuntimeRetry { id, reply })
            .await
    }

    /// `GET /api/experimental/plugin/inbox`：列出插件投递到应用 inbox 的消息。
    pub async fn plugin_inbox_list(&self) -> Result<Vec<InboxRecord>, KernelError> {
        self.request(|reply| Command::PluginInboxList { reply })
            .await
    }

    /// `POST /api/experimental/plugin/inbox/publish`：以插件身份发布消息。
    pub async fn publish_plugin_inbox(
        &self,
        payload: InboxPublish,
    ) -> Result<InboxPublishResponse, KernelError> {
        self.request(|reply| Command::PluginInboxPublish { payload, reply })
            .await
    }

    /// `POST /api/experimental/plugin/inbox/mark`：用户标记消息已读。
    pub async fn mark_plugin_inbox(&self, id: String) -> Result<(), KernelError> {
        self.request(|reply| Command::PluginInboxMark { id, reply })
            .await
    }

    /// `POST /api/experimental/plugin/inbox/delete`：用户删除消息。
    pub async fn delete_plugin_inbox(&self, id: String) -> Result<(), KernelError> {
        self.request(|reply| Command::PluginInboxDelete { id, reply })
            .await
    }

    async fn request<T>(
        &self,
        build: impl FnOnce(crate::command::Reply<T>) -> Command,
    ) -> Result<T, KernelError> {
        let (sender, receiver) = oneshot::channel();
        self.commands
            .send(build(sender))
            .map_err(|_| KernelError::RuntimeStopped)?;
        receiver.await.map_err(|_| KernelError::RuntimeStopped)?
    }
}
