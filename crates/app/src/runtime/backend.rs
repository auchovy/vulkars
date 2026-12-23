// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 后端连接驱动：在进程级 tokio 运行时里通过 `client::Client` 连接 `server`，
//! 把 HTTP 命令与 SSE 事件桥接成 GPUI 可消费的消息通道。
//!
//! 界面层只持有 [`Backend`] 句柄发送命令，并从 [`start`] 返回的接收端读取事件；
//! 网络调用全部留在后台任务里，不阻塞 GPUI 执行器。

use std::collections::BTreeMap;
use std::sync::OnceLock;
use std::time::Duration;

use client::Client;
use client::EventStream;
use futures_util::StreamExt;
use protocol::agent::AgentInfo;
use protocol::command::{CommandInfo, CommandRequest};
use protocol::config::{ConfigEntry, ConfigPatch, MemoryAutoInject, ProviderPatch, ShellOption};
use protocol::credential::{CredentialCreateInput, CredentialEntry};
use protocol::diff::FileDiffInfo;
use protocol::event::Event;
use protocol::form::{FormAnswer, FormInfo};
use protocol::id::{CredentialId, FormId, MessageId, PermissionId, PluginId, SessionId};
use protocol::queue::{QueueDelivery, QueueInfo};
use protocol::integration::{
    CommandConnectInput, ExternalConnectInput, IntegrationAttempt, IntegrationAttemptStatus,
    IntegrationCommandAttempt, IntegrationCommandAttemptStatus, IntegrationConnection,
    IntegrationInfo, KeyConnectInput, OAuthCompleteInput, OAuthConnectInput,
};
use protocol::message::{Message, SessionMessagesQuery, SessionMessagesResponse};
use protocol::model::{ModelInfo, ModelRef, ProviderInfo};
use protocol::permission::{PermissionReply, PermissionRequest};
use protocol::plugin::{
    GuiBundle, InboxPublish, InboxRecord, PluginBundleRequest, PluginCheckRequest,
    PluginIdResponse, PluginInfo, PluginInstallResponse, PluginLocalEntry, PluginReadmeResponse,
    PluginUninstallResponse, PluginUpdateRequest,
};
use protocol::provider::{ProviderModelsEntry, ProviderModelsInput};
use protocol::server::ServerInfo;
use protocol::session::{
    SessionCompactionRequest, SessionCreateRequest, SessionInfo, SessionPromptRequest,
    SessionSnapshot, SessionUpdateRequest,
};
use tokio::runtime::{Builder, Runtime};
use tokio::sync::mpsc;

use crate::providers::connect::ProviderPollOutcome;
use crate::runtime::server::launch;
use crate::settings::model::{MemoryInjectionMode, MemorySettings};

/// 默认连接本机 `server` 的地址。
pub const DEFAULT_SERVER_URL: &str = launch::DEFAULT_SERVER_URL;

/// 重连等待时间。
const RETRY_DELAY: Duration = Duration::from_secs(2);

/// 后端连接地址；显式环境变量优先，其次是本进程托管的本地服务。
pub fn server_url() -> String {
    launch::server_url()
}

/// 从界面发往后端任务的命令。
#[derive(Clone, Debug)]
pub enum BackendCommand {
    ListSessions,
    ListModels,
    CreateSession {
        title: Option<String>,
        model: Option<ModelRef>,
    },
    LoadSession {
        session_id: SessionId,
    },
    SubmitPrompt {
        session_id: SessionId,
        text: String,
    },
    SwitchModel {
        session_id: SessionId,
        model: ModelRef,
    },
    CancelTurn {
        session_id: SessionId,
    },
    UpdateSession {
        session_id: SessionId,
        update: SessionUpdateRequest,
        attempt: u32,
    },
    SwitchAgent {
        session_id: SessionId,
        agent: String,
    },
    SubmitPromptRequest {
        session_id: SessionId,
        request: SessionPromptRequest,
    },
    CompactSession {
        session_id: SessionId,
        request: SessionCompactionRequest,
        attempt: u32,
    },
    ListQueue {
        session_id: SessionId,
        attempt: u32,
    },
    UpdateQueue {
        session_id: SessionId,
        queue_id: MessageId,
        delivery: QueueDelivery,
        attempt: u32,
    },
    CancelQueue {
        session_id: SessionId,
        queue_id: MessageId,
        attempt: u32,
    },
    RunCommand {
        session_id: SessionId,
        request: CommandRequest,
    },
    ListCommands,
    ListAgents,
    ListShells,
    SessionContext {
        session_id: SessionId,
    },
    SessionDiff {
        session_id: SessionId,
        from: Option<MessageId>,
        to: Option<MessageId>,
    },
    SessionMessages {
        session_id: SessionId,
        query: SessionMessagesQuery,
    },
    ResolvePermission {
        session_id: SessionId,
        request_id: PermissionId,
        reply: PermissionReply,
    },
    ListPermissionRequests {
        attempt: u32,
    },
    ListForms {
        session_id: Option<SessionId>,
        attempt: u32,
    },
    ReplyForm {
        session_id: SessionId,
        form_id: FormId,
        answer: FormAnswer,
        attempt: u32,
    },
    CancelForm {
        session_id: SessionId,
        form_id: FormId,
        message: Option<String>,
        attempt: u32,
    },
    LoadConfig,
    ListProviders,
    ListCredentials,
    ListIntegrations,
    UpdateConfig {
        patch: ConfigPatch,
    },
    CreateCredential {
        input: CredentialCreateInput,
        attempt: u32,
    },
    ActivateCredential {
        id: CredentialId,
        attempt: u32,
    },
    DeleteCredential {
        id: CredentialId,
        attempt: u32,
    },
    UpdateCredential {
        id: CredentialId,
        label: String,
        attempt: u32,
    },
    ProbeProviderModels {
        input: ProviderModelsInput,
        attempt: u32,
    },
    SaveCustomProvider {
        id: String,
        patch: ProviderPatch,
        api_key: String,
        attempt: u32,
    },
    DeleteCustomProvider {
        id: String,
        attempt: u32,
    },
    DisconnectProvider {
        integration_id: String,
        attempt: u32,
    },
    GetIntegration {
        integration_id: String,
        attempt: u32,
    },
    ConnectIntegrationKey {
        integration_id: String,
        input: KeyConnectInput,
        attempt: u32,
    },
    ConnectIntegrationExternal {
        integration_id: String,
        input: ExternalConnectInput,
        attempt: u32,
    },
    ConnectIntegrationOAuth {
        integration_id: String,
        input: OAuthConnectInput,
        attempt: u32,
    },
    OAuthAttemptStatus {
        integration_id: String,
        attempt_id: String,
        attempt: u32,
    },
    CompleteOAuthAttempt {
        integration_id: String,
        attempt_id: String,
        input: OAuthCompleteInput,
        attempt: u32,
    },
    CancelOAuthAttempt {
        integration_id: String,
        attempt_id: String,
    },
    ConnectIntegrationCommand {
        integration_id: String,
        input: CommandConnectInput,
        attempt: u32,
    },
    CommandAttemptStatus {
        integration_id: String,
        attempt_id: String,
        attempt: u32,
    },
    CancelCommandAttempt {
        integration_id: String,
        attempt_id: String,
    },
    SyncCatalog {
        attempt: Option<u32>,
    },
    ListPlugins {
        attempt: u32,
    },
    LocalPlugins {
        attempt: u32,
    },
    CatalogPlugins {
        attempt: u32,
    },
    PluginReadme {
        id: PluginId,
        version: Option<String>,
        attempt: u32,
    },
    InstallPlugin {
        request: PluginBundleRequest,
        attempt: u32,
    },
    UninstallPlugin {
        id: PluginId,
        attempt: u32,
    },
    ReloadPlugin {
        id: PluginId,
        attempt: u32,
    },
    RetryPluginRuntime {
        id: PluginId,
        attempt: u32,
    },
    PluginGui {
        id: PluginId,
        attempt: u32,
    },
    CheckPlugins {
        request: PluginCheckRequest,
        attempt: u32,
    },
    UpdatePlugins {
        request: PluginUpdateRequest,
        attempt: u32,
    },
    ListPluginInbox {
        attempt: u32,
    },
    PublishPluginInbox {
        payload: InboxPublish,
        attempt: u32,
    },
    MarkPluginInbox {
        id: String,
        attempt: u32,
    },
    DeletePluginInbox {
        id: String,
        attempt: u32,
    },
}

/// 后端任务发回界面的事件。
#[derive(Debug)]
pub enum BackendEvent {
    Connecting,
    Connected {
        info: ServerInfo,
    },
    Disconnected {
        error: String,
    },
    Sessions {
        sessions: Vec<SessionInfo>,
    },
    Models {
        models: Vec<ModelInfo>,
        default: Option<ModelInfo>,
    },
    SessionCreated {
        session: SessionInfo,
    },
    Snapshot {
        snapshot: SessionSnapshot,
    },
    PromptAccepted {
        session_id: SessionId,
    },
    ModelSwitched {
        session_id: SessionId,
        model: ModelRef,
    },
    SessionUpdated {
        attempt: u32,
        session_id: SessionId,
    },
    AgentSwitched {
        session_id: SessionId,
        agent: String,
    },
    SessionCompacted {
        attempt: u32,
        session_id: SessionId,
        queue: QueueInfo,
    },
    QueueListed {
        attempt: u32,
        session_id: SessionId,
        items: Vec<QueueInfo>,
    },
    QueueUpdated {
        attempt: u32,
        session_id: SessionId,
        queue_id: MessageId,
    },
    QueueCancelled {
        attempt: u32,
        session_id: SessionId,
        queue_id: MessageId,
    },
    FormsListed {
        attempt: u32,
        session_id: Option<SessionId>,
        forms: Vec<FormInfo>,
    },
    PermissionRequests {
        attempt: u32,
        requests: Vec<PermissionRequest>,
    },
    Commands {
        commands: Vec<CommandInfo>,
    },
    Agents {
        agents: Vec<AgentInfo>,
    },
    Shells {
        shells: Vec<ShellOption>,
    },
    SessionContextLoaded {
        session_id: SessionId,
        messages: Vec<Message>,
    },
    SessionDiffLoaded {
        session_id: SessionId,
        diffs: Vec<FileDiffInfo>,
    },
    SessionMessagesLoaded {
        session_id: SessionId,
        cursor: Option<String>,
        response: SessionMessagesResponse,
    },
    SessionMessagesFailed {
        session_id: SessionId,
        cursor: Option<String>,
    },
    Memory {
        memory: MemorySettings,
    },
    Providers {
        providers: Vec<ProviderInfo>,
    },
    Credentials {
        credentials: Vec<CredentialEntry>,
    },
    ProvidersFailed {
        error: String,
    },
    CredentialsFailed {
        error: String,
    },
    ConfigEntries {
        entries: Vec<ConfigEntry>,
    },
    ConfigFailed {
        error: String,
    },
    Integrations {
        integrations: Vec<IntegrationInfo>,
    },
    IntegrationsFailed {
        error: String,
    },
    ProviderModels {
        attempt: u32,
        entries: Vec<ProviderModelsEntry>,
    },
    ProviderModelsFailed {
        attempt: u32,
        message: String,
    },
    IntegrationLoaded {
        attempt: u32,
        integration: Option<IntegrationInfo>,
    },
    IntegrationStartFailed {
        attempt: u32,
        error: String,
    },
    OAuthStarted {
        attempt: u32,
        authorization: IntegrationAttempt,
    },
    CommandStarted {
        attempt: u32,
        command: IntegrationCommandAttempt,
    },
    IntegrationExternalSaved {
        attempt: u32,
    },
    IntegrationPolled {
        attempt: u32,
        outcome: ProviderPollOutcome,
    },
    IntegrationSubmitted {
        attempt: u32,
    },
    IntegrationSubmitFailed {
        attempt: u32,
        error: String,
    },
    IntegrationRefreshed {
        attempt: u32,
    },
    Plugins {
        attempt: u32,
        plugins: Vec<PluginInfo>,
    },
    LocalPlugins {
        attempt: u32,
        plugins: Vec<PluginLocalEntry>,
    },
    CatalogPlugins {
        attempt: u32,
        plugins: Vec<PluginLocalEntry>,
    },
    PluginReadme {
        attempt: u32,
        id: PluginId,
        readme: PluginReadmeResponse,
    },
    PluginInstalled {
        attempt: u32,
        result: PluginInstallResponse,
    },
    PluginUninstalled {
        attempt: u32,
        result: PluginUninstallResponse,
    },
    PluginReloaded {
        attempt: u32,
        result: PluginIdResponse,
    },
    PluginRuntimeRetried {
        attempt: u32,
        result: PluginIdResponse,
    },
    PluginGui {
        attempt: u32,
        id: PluginId,
        bundle: GuiBundle,
    },
    PluginsChecked {
        attempt: u32,
        plugins: Vec<PluginInfo>,
    },
    PluginsUpdated {
        attempt: u32,
    },
    PluginInbox {
        attempt: u32,
        items: Vec<InboxRecord>,
    },
    PluginInboxPublished {
        attempt: u32,
        id: String,
    },
    PluginInboxMarked {
        attempt: u32,
        id: String,
    },
    PluginInboxDeleted {
        attempt: u32,
        id: String,
    },
    ActionSucceeded {
        attempt: u32,
    },
    ActionFailed {
        attempt: u32,
        error: String,
    },
    Event(Event),
    Failed {
        message: String,
    },
}

/// 界面侧后端句柄；克隆后共享同一条命令通道。
#[derive(Clone)]
pub struct Backend {
    commands: mpsc::UnboundedSender<BackendCommand>,
}

impl Backend {
    /// 发送一条命令；后台任务已退出时静默忽略。
    pub fn send(&self, command: BackendCommand) {
        let _ = self.commands.send(command);
    }
}

/// 启动后端任务，返回界面侧句柄与事件接收端。
pub fn start(url: String) -> (Backend, mpsc::UnboundedReceiver<BackendEvent>) {
    let (command_tx, command_rx) = mpsc::unbounded_channel();
    let (event_tx, event_rx) = mpsc::unbounded_channel();
    runtime().spawn(run(url, command_rx, event_tx));
    (
        Backend {
            commands: command_tx,
        },
        event_rx,
    )
}

/// 在共享后端运行时上调度一次性任务；任务通过通道把结果送回界面。
///
/// 侧栏等不持有 [`Backend`] 句柄的实体用它直接读取或修改后端状态，
/// 避免把一次性请求塞进主命令通道再转发。
pub fn spawn_task(future: impl std::future::Future<Output = ()> + Send + 'static) {
    runtime().spawn(future);
}

/// GPUI 自身执行器不能承载 reqwest 的 tokio IO，网络任务统一放在这里。
fn runtime() -> &'static Runtime {
    static RUNTIME: OnceLock<Runtime> = OnceLock::new();
    RUNTIME.get_or_init(|| {
        Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("vulkars-backend")
            .enable_all()
            .build()
            .expect("failed to start backend runtime")
    })
}

async fn run(
    url: String,
    mut commands: mpsc::UnboundedReceiver<BackendCommand>,
    events: mpsc::UnboundedSender<BackendEvent>,
) {
    let client = Client::new(url);
    loop {
        let _ = events.send(BackendEvent::Connecting);
        match connect(&client).await {
            Ok((info, stream)) => {
                let _ = events.send(BackendEvent::Connected { info });
                if !pump(&client, stream, &mut commands, &events).await {
                    return;
                }
            }
            Err(error) => {
                let _ = events.send(BackendEvent::Disconnected {
                    error: error.to_string(),
                });
            }
        }
        if !idle_before_retry(&mut commands, &events).await {
            return;
        }
    }
}

async fn connect(client: &Client) -> Result<(ServerInfo, EventStream), client::ClientError> {
    let info = client.info().await?;
    let stream = client.subscribe().await?;
    Ok((info, stream))
}

/// 在已连接状态下同时处理命令和 SSE 事件；返回 `false` 表示界面已关闭。
async fn pump(
    client: &Client,
    mut stream: EventStream,
    commands: &mut mpsc::UnboundedReceiver<BackendCommand>,
    events: &mpsc::UnboundedSender<BackendEvent>,
) -> bool {
    loop {
        tokio::select! {
            command = commands.recv() => {
                let Some(command) = command else {
                    return false;
                };
                handle_command(client, command, events).await;
            }
            item = stream.next() => match item {
                Some(Ok(event)) => {
                    let _ = events.send(BackendEvent::Event(event));
                }
                Some(Err(error)) => {
                    let _ = events.send(BackendEvent::Disconnected {
                        error: error.to_string(),
                    });
                    return true;
                }
                None => {
                    let _ = events.send(BackendEvent::Disconnected {
                        error: "event stream closed".to_owned(),
                    });
                    return true;
                }
            }
        }
    }
}

/// 断线期间等待重连，同时拒绝到达的命令，避免断线前的操作在重连后意外执行。
async fn idle_before_retry(
    commands: &mut mpsc::UnboundedReceiver<BackendCommand>,
    events: &mpsc::UnboundedSender<BackendEvent>,
) -> bool {
    let delay = tokio::time::sleep(RETRY_DELAY);
    tokio::pin!(delay);
    loop {
        tokio::select! {
            _ = &mut delay => return true,
            command = commands.recv() => {
                if command.is_none() {
                    return false;
                }
                let _ = events.send(BackendEvent::Failed {
                    message: "尚未连接到后端服务".to_owned(),
                });
            }
        }
    }
}

async fn handle_command(
    client: &Client,
    command: BackendCommand,
    events: &mpsc::UnboundedSender<BackendEvent>,
) {
    match command {
        BackendCommand::ListSessions => refresh_sessions(client, events).await,
        BackendCommand::ListModels => load_models(client, events).await,
        BackendCommand::CreateSession { title, model } => {
            let request = SessionCreateRequest {
                title,
                model,
                ..Default::default()
            };
            match client.create_session_with(&request).await {
                Ok(session) => {
                    let _ = events.send(BackendEvent::SessionCreated { session });
                }
                Err(error) => send_failure(events, error),
            }
        }
        BackendCommand::LoadSession { session_id } => match client.get_session(&session_id).await {
            Ok(snapshot) => {
                let _ = events.send(BackendEvent::Snapshot { snapshot });
            }
            Err(error) => send_failure(events, error),
        },
        BackendCommand::SubmitPrompt { session_id, text } => {
            match client.submit_prompt(&session_id, &text).await {
                Ok(()) => {
                    let _ = events.send(BackendEvent::PromptAccepted { session_id });
                }
                Err(error) => send_failure(events, error),
            }
        }
        BackendCommand::SwitchModel { session_id, model } => {
            match client.switch_model(&session_id, &model).await {
                Ok(()) => {
                    let _ = events.send(BackendEvent::ModelSwitched { session_id, model });
                }
                Err(error) => send_failure(events, error),
            }
        }
        BackendCommand::CancelTurn { session_id } => {
            if let Err(error) = client.cancel_turn(&session_id).await {
                send_failure(events, error);
            }
        }
        BackendCommand::UpdateSession {
            session_id,
            update,
            attempt,
        } => match client.update_session(&session_id, &update).await {
            Ok(()) => {
                let _ = events.send(BackendEvent::SessionUpdated {
                    attempt,
                    session_id,
                });
                refresh_sessions(client, events).await;
            }
            Err(error) => send_action_failure(events, attempt, error),
        },
        BackendCommand::SwitchAgent { session_id, agent } => {
            match client.switch_agent(&session_id, &agent).await {
                Ok(()) => {
                    let _ = events.send(BackendEvent::AgentSwitched { session_id, agent });
                }
                Err(error) => send_failure(events, error),
            }
        }
        BackendCommand::SubmitPromptRequest {
            session_id,
            request,
        } => match client.submit_prompt_request(&session_id, &request).await {
            Ok(()) => {
                let _ = events.send(BackendEvent::PromptAccepted { session_id });
            }
            Err(error) => send_failure(events, error),
        },
        BackendCommand::CompactSession {
            session_id,
            request,
            attempt,
        } => match client.compact_session(&session_id, &request).await {
            Ok(queue) => {
                let _ = events.send(BackendEvent::SessionCompacted {
                    attempt,
                    session_id,
                    queue,
                });
            }
            Err(error) => send_action_failure(events, attempt, error),
        },
        BackendCommand::ListQueue {
            session_id,
            attempt,
        } => match client.list_queue(&session_id).await {
            Ok(items) => {
                let _ = events.send(BackendEvent::QueueListed {
                    attempt,
                    session_id,
                    items,
                });
            }
            Err(error) => send_action_failure(events, attempt, error),
        },
        BackendCommand::UpdateQueue {
            session_id,
            queue_id,
            delivery,
            attempt,
        } => match client.update_queue(&session_id, &queue_id, delivery).await {
            Ok(()) => {
                let _ = events.send(BackendEvent::QueueUpdated {
                    attempt,
                    session_id,
                    queue_id,
                });
            }
            Err(error) => send_action_failure(events, attempt, error),
        },
        BackendCommand::CancelQueue {
            session_id,
            queue_id,
            attempt,
        } => match client.cancel_queue(&session_id, &queue_id).await {
            Ok(()) => {
                let _ = events.send(BackendEvent::QueueCancelled {
                    attempt,
                    session_id,
                    queue_id,
                });
            }
            Err(error) => send_action_failure(events, attempt, error),
        },
        BackendCommand::RunCommand {
            session_id,
            request,
        } => {
            if let Err(error) = client.run_command(&session_id, &request).await {
                send_failure(events, error);
            }
        }
        BackendCommand::ListCommands => match client.list_commands().await {
            Ok(commands) => {
                let _ = events.send(BackendEvent::Commands { commands });
            }
            Err(error) => send_failure(events, error),
        },
        BackendCommand::ListAgents => match client.list_agents().await {
            Ok(agents) => {
                let _ = events.send(BackendEvent::Agents { agents });
            }
            Err(error) => send_failure(events, error),
        },
        BackendCommand::ListShells => match client.list_shells().await {
            Ok(shells) => {
                let _ = events.send(BackendEvent::Shells { shells });
            }
            Err(error) => send_failure(events, error),
        },
        BackendCommand::SessionContext { session_id } => {
            match client.session_context(&session_id).await {
                Ok(messages) => {
                    let _ = events.send(BackendEvent::SessionContextLoaded {
                        session_id,
                        messages,
                    });
                }
                Err(error) => send_failure(events, error),
            }
        }
        BackendCommand::SessionDiff {
            session_id,
            from,
            to,
        } => {
            match client
                .session_diff(&session_id, from.as_ref(), to.as_ref())
                .await
            {
                Ok(diffs) => {
                    let _ = events.send(BackendEvent::SessionDiffLoaded { session_id, diffs });
                }
                Err(error) => send_failure(events, error),
            }
        }
        BackendCommand::SessionMessages { session_id, query } => {
            let cursor = query.cursor.clone();
            match client.session_messages(&session_id, &query).await {
                Ok(response) => {
                    let _ = events.send(BackendEvent::SessionMessagesLoaded {
                        session_id,
                        cursor,
                        response,
                    });
                }
                Err(error) => {
                    let _ = events.send(BackendEvent::SessionMessagesFailed { session_id, cursor });
                    send_failure(events, error);
                }
            }
        }
        BackendCommand::ResolvePermission {
            session_id,
            request_id,
            reply,
        } => {
            if let Err(error) = client
                .resolve_permission(&session_id, &request_id, reply)
                .await
            {
                send_failure(events, error);
            }
        }
        BackendCommand::ListPermissionRequests { attempt } => {
            match client.list_permission_requests(None).await {
                Ok(response) => {
                    let _ = events.send(BackendEvent::PermissionRequests {
                        attempt,
                        requests: response.data,
                    });
                }
                Err(error) => send_action_failure(events, attempt, error),
            }
        }
        BackendCommand::ListForms {
            session_id,
            attempt,
        } => {
            let result = match &session_id {
                Some(session_id) => client.list_forms(session_id).await,
                None => client.list_all_forms().await,
            };
            match result {
                Ok(forms) => {
                    let _ = events.send(BackendEvent::FormsListed {
                        attempt,
                        session_id,
                        forms,
                    });
                }
                Err(error) => send_action_failure(events, attempt, error),
            }
        }
        BackendCommand::ReplyForm {
            session_id,
            form_id,
            answer,
            attempt,
        } => match client.reply_form(&session_id, &form_id, &answer).await {
            Ok(()) => {
                let _ = events.send(BackendEvent::ActionSucceeded { attempt });
            }
            Err(error) => send_action_failure(events, attempt, error),
        },
        BackendCommand::CancelForm {
            session_id,
            form_id,
            message,
            attempt,
        } => match client
            .cancel_form(&session_id, &form_id, message.as_deref())
            .await
        {
            Ok(()) => {
                let _ = events.send(BackendEvent::ActionSucceeded { attempt });
            }
            Err(error) => send_action_failure(events, attempt, error),
        },
        BackendCommand::LoadConfig => match client.get_config(None).await {
            Ok(entries) => {
                let _ = events.send(BackendEvent::Memory {
                    memory: memory_from_entries(&entries),
                });
                let _ = events.send(BackendEvent::ConfigEntries { entries });
            }
            Err(error) => {
                let _ = events.send(BackendEvent::ConfigFailed {
                    error: error_message(error, "无法加载配置"),
                });
            }
        },
        BackendCommand::ListProviders => match client.list_providers(None).await {
            Ok(response) => {
                let _ = events.send(BackendEvent::Providers {
                    providers: response.data,
                });
            }
            Err(error) => {
                let _ = events.send(BackendEvent::ProvidersFailed {
                    error: error_message(error, "无法加载提供商"),
                });
            }
        },
        BackendCommand::ListCredentials => match client.list_credentials().await {
            Ok(credentials) => {
                let _ = events.send(BackendEvent::Credentials { credentials });
            }
            Err(error) => {
                let _ = events.send(BackendEvent::CredentialsFailed {
                    error: error_message(error, "无法读取凭据"),
                });
            }
        },
        BackendCommand::ListIntegrations => refresh_integrations(client, events).await,
        BackendCommand::UpdateConfig { patch } => match client.update_config(&patch).await {
            Ok(()) => refresh_settings(client, events).await,
            Err(error) => send_failure(events, error),
        },
        BackendCommand::CreateCredential { input, attempt } => {
            match client.create_credential(&input).await {
                Ok(_) => {
                    refresh_providers(client, events).await;
                    send_action_success(events, attempt);
                }
                Err(error) => send_action_failure(events, attempt, error),
            }
        }
        BackendCommand::ActivateCredential { id, attempt } => {
            match client.activate_credential(&id).await {
                Ok(()) => {
                    refresh_providers(client, events).await;
                    send_action_success(events, attempt);
                }
                Err(error) => send_action_failure(events, attempt, error),
            }
        }
        BackendCommand::DeleteCredential { id, attempt } => {
            match client.delete_credential(&id).await {
                Ok(()) => {
                    refresh_providers(client, events).await;
                    send_action_success(events, attempt);
                }
                Err(error) => send_action_failure(events, attempt, error),
            }
        }
        BackendCommand::UpdateCredential { id, label, attempt } => {
            match client.update_credential(&id, &label).await {
                Ok(()) => {
                    refresh_providers(client, events).await;
                    send_action_success(events, attempt);
                }
                Err(error) => send_action_failure(events, attempt, error),
            }
        }
        BackendCommand::ProbeProviderModels { input, attempt } => {
            match client.list_provider_models(&input).await {
                Ok(entries) => {
                    let _ = events.send(BackendEvent::ProviderModels { attempt, entries });
                }
                Err(error) => {
                    let _ = events.send(BackendEvent::ProviderModelsFailed {
                        attempt,
                        message: probe_error_message(error),
                    });
                }
            }
        }
        BackendCommand::SaveCustomProvider {
            id,
            patch,
            api_key,
            attempt,
        } => match save_custom_provider(client, &id, &patch, &api_key).await {
            Ok(()) => {
                refresh_settings(client, events).await;
                send_action_success(events, attempt);
            }
            Err(message) => send_action_error(events, attempt, message),
        },
        BackendCommand::DeleteCustomProvider { id, attempt } => {
            match delete_custom_provider(client, &id).await {
                Ok(()) => {
                    refresh_settings(client, events).await;
                    send_action_success(events, attempt);
                }
                Err(message) => send_action_error(events, attempt, message),
            }
        }
        BackendCommand::DisconnectProvider {
            integration_id,
            attempt,
        } => match disconnect_provider(client, &integration_id).await {
            Ok(()) => {
                refresh_providers(client, events).await;
                send_action_success(events, attempt);
            }
            Err(message) => send_action_error(events, attempt, message),
        },
        BackendCommand::GetIntegration {
            integration_id,
            attempt,
        } => {
            let integration = match client.get_integration(&integration_id, None).await {
                Ok(response) => Some(response.data),
                Err(_) => None,
            };
            let _ = events.send(BackendEvent::IntegrationLoaded {
                attempt,
                integration,
            });
        }
        BackendCommand::ConnectIntegrationKey {
            integration_id,
            input,
            attempt,
        } => match client
            .connect_integration_key(&integration_id, &input)
            .await
        {
            Ok(()) => {
                let _ = events.send(BackendEvent::IntegrationSubmitted { attempt });
            }
            Err(error) => {
                let _ = events.send(BackendEvent::IntegrationSubmitFailed {
                    attempt,
                    error: error_message(error, "保存 API 密钥失败"),
                });
            }
        },
        BackendCommand::ConnectIntegrationExternal {
            integration_id,
            input,
            attempt,
        } => match client
            .connect_integration_external(&integration_id, &input)
            .await
        {
            Ok(()) => {
                let _ = events.send(BackendEvent::IntegrationExternalSaved { attempt });
            }
            Err(error) => {
                let _ = events.send(BackendEvent::IntegrationStartFailed {
                    attempt,
                    error: error_message(error, "保存外部连接失败"),
                });
            }
        },
        BackendCommand::ConnectIntegrationOAuth {
            integration_id,
            input,
            attempt,
        } => match client
            .connect_integration_oauth(&integration_id, &input, None)
            .await
        {
            Ok(response) => {
                let _ = events.send(BackendEvent::OAuthStarted {
                    attempt,
                    authorization: response.data,
                });
            }
            Err(error) => {
                let _ = events.send(BackendEvent::IntegrationStartFailed {
                    attempt,
                    error: error_message(error, "启动 OAuth 授权失败"),
                });
            }
        },
        BackendCommand::OAuthAttemptStatus {
            integration_id,
            attempt_id,
            attempt,
        } => {
            let outcome = match client
                .oauth_attempt_status(&integration_id, &attempt_id, None)
                .await
            {
                Ok(response) => match response.data {
                    IntegrationAttemptStatus::Pending { .. } => {
                        ProviderPollOutcome::Pending { output: None }
                    }
                    IntegrationAttemptStatus::Complete { .. } => ProviderPollOutcome::Complete,
                    IntegrationAttemptStatus::Expired { .. } => ProviderPollOutcome::Failed {
                        error: "授权已过期".to_owned(),
                    },
                    IntegrationAttemptStatus::Failed { message, .. } => {
                        ProviderPollOutcome::Failed {
                            error: if message.is_empty() {
                                "授权失败".to_owned()
                            } else {
                                message
                            },
                        }
                    }
                },
                Err(error) => ProviderPollOutcome::Unreachable {
                    error: error_message(error, "查询授权状态失败"),
                },
            };
            let _ = events.send(BackendEvent::IntegrationPolled { attempt, outcome });
        }
        BackendCommand::CompleteOAuthAttempt {
            integration_id,
            attempt_id,
            input,
            attempt,
        } => match client
            .complete_oauth_attempt(&integration_id, &attempt_id, &input, None)
            .await
        {
            Ok(()) => {
                let _ = events.send(BackendEvent::IntegrationSubmitted { attempt });
            }
            Err(error) => {
                let _ = events.send(BackendEvent::IntegrationSubmitFailed {
                    attempt,
                    error: error_message(error, "授权码无效"),
                });
            }
        },
        BackendCommand::CancelOAuthAttempt {
            integration_id,
            attempt_id,
        } => {
            let _ = client
                .cancel_oauth_attempt(&integration_id, &attempt_id, None)
                .await;
        }
        BackendCommand::ConnectIntegrationCommand {
            integration_id,
            input,
            attempt,
        } => match client
            .connect_integration_command(&integration_id, &input, None)
            .await
        {
            Ok(response) => {
                let _ = events.send(BackendEvent::CommandStarted {
                    attempt,
                    command: response.data,
                });
            }
            Err(error) => {
                let _ = events.send(BackendEvent::IntegrationStartFailed {
                    attempt,
                    error: error_message(error, "启动命令行认证失败"),
                });
            }
        },
        BackendCommand::CommandAttemptStatus {
            integration_id,
            attempt_id,
            attempt,
        } => {
            let outcome = match client
                .command_attempt_status(&integration_id, &attempt_id, None)
                .await
            {
                Ok(response) => match response.data {
                    IntegrationCommandAttemptStatus::Pending { message, .. } => {
                        ProviderPollOutcome::Pending {
                            output: Some(message.unwrap_or_default()),
                        }
                    }
                    IntegrationCommandAttemptStatus::Complete { .. } => {
                        ProviderPollOutcome::Complete
                    }
                    IntegrationCommandAttemptStatus::Expired { .. } => {
                        ProviderPollOutcome::Failed {
                            error: "认证已过期".to_owned(),
                        }
                    }
                    IntegrationCommandAttemptStatus::Failed { message, .. } => {
                        ProviderPollOutcome::Failed {
                            error: if message.is_empty() {
                                "认证失败".to_owned()
                            } else {
                                message
                            },
                        }
                    }
                },
                Err(error) => ProviderPollOutcome::Failed {
                    error: error_message(error, "查询认证状态失败"),
                },
            };
            let _ = events.send(BackendEvent::IntegrationPolled { attempt, outcome });
        }
        BackendCommand::CancelCommandAttempt {
            integration_id,
            attempt_id,
        } => {
            let _ = client
                .cancel_command_attempt(&integration_id, &attempt_id, None)
                .await;
        }
        BackendCommand::SyncCatalog { attempt } => {
            refresh_providers(client, events).await;
            if let Some(attempt) = attempt {
                let _ = events.send(BackendEvent::IntegrationRefreshed { attempt });
            }
        }
        BackendCommand::ListPlugins { attempt } => match client.list_plugins(None).await {
            Ok(response) => {
                let _ = events.send(BackendEvent::Plugins {
                    attempt,
                    plugins: response.data,
                });
            }
            Err(error) => send_action_failure(events, attempt, error),
        },
        BackendCommand::LocalPlugins { attempt } => match client.local_plugins(None).await {
            Ok(response) => {
                let _ = events.send(BackendEvent::LocalPlugins {
                    attempt,
                    plugins: response.data,
                });
            }
            Err(error) => send_action_failure(events, attempt, error),
        },
        BackendCommand::CatalogPlugins { attempt } => match client.catalog_plugins(None).await {
            Ok(response) => {
                let _ = events.send(BackendEvent::CatalogPlugins {
                    attempt,
                    plugins: response.data,
                });
            }
            Err(error) => send_action_failure(events, attempt, error),
        },
        BackendCommand::PluginReadme {
            id,
            version,
            attempt,
        } => match client.plugin_readme(&id, version.as_deref(), None).await {
            Ok(response) => {
                let _ = events.send(BackendEvent::PluginReadme {
                    attempt,
                    id,
                    readme: response.data,
                });
            }
            Err(error) => send_action_failure(events, attempt, error),
        },
        BackendCommand::InstallPlugin { request, attempt } => {
            match client.install_plugin(&request, None).await {
                Ok(response) => {
                    let _ = events.send(BackendEvent::PluginInstalled {
                        attempt,
                        result: response.data,
                    });
                }
                Err(error) => send_action_failure(events, attempt, error),
            }
        }
        BackendCommand::UninstallPlugin { id, attempt } => {
            match client.uninstall_plugin(&id, None).await {
                Ok(response) => {
                    let _ = events.send(BackendEvent::PluginUninstalled {
                        attempt,
                        result: response.data,
                    });
                }
                Err(error) => send_action_failure(events, attempt, error),
            }
        }
        BackendCommand::ReloadPlugin { id, attempt } => {
            match client.reload_plugin(&id, None).await {
                Ok(response) => {
                    let _ = events.send(BackendEvent::PluginReloaded {
                        attempt,
                        result: response.data,
                    });
                }
                Err(error) => send_action_failure(events, attempt, error),
            }
        }
        BackendCommand::RetryPluginRuntime { id, attempt } => {
            match client.runtime_retry(&id, None).await {
                Ok(response) => {
                    let _ = events.send(BackendEvent::PluginRuntimeRetried {
                        attempt,
                        result: response.data,
                    });
                }
                Err(error) => send_action_failure(events, attempt, error),
            }
        }
        BackendCommand::PluginGui { id, attempt } => match client.get_plugin_gui(&id, None).await {
            Ok(response) => {
                let _ = events.send(BackendEvent::PluginGui {
                    attempt,
                    id,
                    bundle: response.data,
                });
            }
            Err(error) => send_action_failure(events, attempt, error),
        },
        BackendCommand::CheckPlugins { request, attempt } => {
            match client.check_plugins(&request, None).await {
                Ok(response) => {
                    let _ = events.send(BackendEvent::PluginsChecked {
                        attempt,
                        plugins: response.data,
                    });
                }
                Err(error) => send_action_failure(events, attempt, error),
            }
        }
        BackendCommand::UpdatePlugins { request, attempt } => {
            match client.update_plugins(&request, None).await {
                Ok(()) => {
                    let _ = events.send(BackendEvent::PluginsUpdated { attempt });
                }
                Err(error) => send_action_failure(events, attempt, error),
            }
        }
        BackendCommand::ListPluginInbox { attempt } => match client.plugin_inbox_list(None).await {
            Ok(response) => {
                let _ = events.send(BackendEvent::PluginInbox {
                    attempt,
                    items: response.data,
                });
            }
            Err(error) => send_action_failure(events, attempt, error),
        },
        BackendCommand::PublishPluginInbox { payload, attempt } => {
            match client.publish_plugin_inbox(&payload, None).await {
                Ok(response) => {
                    let _ = events.send(BackendEvent::PluginInboxPublished {
                        attempt,
                        id: response.data.id,
                    });
                }
                Err(error) => send_action_failure(events, attempt, error),
            }
        }
        BackendCommand::MarkPluginInbox { id, attempt } => {
            match client.mark_plugin_inbox(&id, None).await {
                Ok(()) => {
                    let _ = events.send(BackendEvent::PluginInboxMarked { attempt, id });
                }
                Err(error) => send_action_failure(events, attempt, error),
            }
        }
        BackendCommand::DeletePluginInbox { id, attempt } => {
            match client.delete_plugin_inbox(&id, None).await {
                Ok(()) => {
                    let _ = events.send(BackendEvent::PluginInboxDeleted { attempt, id });
                }
                Err(error) => send_action_failure(events, attempt, error),
            }
        }
    }
}

async fn refresh_sessions(client: &Client, events: &mpsc::UnboundedSender<BackendEvent>) {
    match client.list_sessions().await {
        Ok(sessions) => {
            let _ = events.send(BackendEvent::Sessions { sessions });
        }
        Err(error) => send_failure(events, error),
    }
}

async fn load_models(client: &Client, events: &mpsc::UnboundedSender<BackendEvent>) {
    let models = match client.list_models(None, None).await {
        Ok(response) => response.data,
        Err(error) => return send_failure(events, error),
    };
    let default = match client.default_model(None).await {
        Ok(response) => response.data,
        Err(error) => return send_failure(events, error),
    };
    let _ = events.send(BackendEvent::Models { models, default });
}

/// 配置或凭据变更后重新读取配置文档、provider、凭据与模型目录，保证设置页与输入区一致。
async fn refresh_settings(client: &Client, events: &mpsc::UnboundedSender<BackendEvent>) {
    match client.get_config(None).await {
        Ok(entries) => {
            let _ = events.send(BackendEvent::Memory {
                memory: memory_from_entries(&entries),
            });
            let _ = events.send(BackendEvent::ConfigEntries { entries });
        }
        Err(error) => {
            let _ = events.send(BackendEvent::ConfigFailed {
                error: error_message(error, "无法加载配置"),
            });
        }
    }
    refresh_providers(client, events).await;
}

/// 凭据变更后刷新 provider、凭据、集成列表与模型目录（模型可用性取决于凭据）。
async fn refresh_providers(client: &Client, events: &mpsc::UnboundedSender<BackendEvent>) {
    match client.list_providers(None).await {
        Ok(response) => {
            let _ = events.send(BackendEvent::Providers {
                providers: response.data,
            });
        }
        Err(error) => {
            let _ = events.send(BackendEvent::ProvidersFailed {
                error: error_message(error, "无法加载提供商"),
            });
        }
    }
    match client.list_credentials().await {
        Ok(credentials) => {
            let _ = events.send(BackendEvent::Credentials { credentials });
        }
        Err(error) => {
            let _ = events.send(BackendEvent::CredentialsFailed {
                error: error_message(error, "无法读取凭据"),
            });
        }
    }
    refresh_integrations(client, events).await;
    load_models(client, events).await;
}

/// 读取集成与连接状态。
async fn refresh_integrations(client: &Client, events: &mpsc::UnboundedSender<BackendEvent>) {
    match client.list_integrations(None).await {
        Ok(response) => {
            let _ = events.send(BackendEvent::Integrations {
                integrations: response.data,
            });
        }
        Err(error) => {
            let _ = events.send(BackendEvent::IntegrationsFailed {
                error: error_message(error, "无法加载集成"),
            });
        }
    }
}

/// 保存自定义提供商配置，并在填写新密钥时把它写入凭据存储。
async fn save_custom_provider(
    client: &Client,
    id: &str,
    patch: &ProviderPatch,
    api_key: &str,
) -> Result<(), String> {
    let mut providers = BTreeMap::new();
    providers.insert(id.to_owned(), Some(patch.clone()));
    client
        .update_config(&ConfigPatch {
            providers: Some(providers),
            ..ConfigPatch::default()
        })
        .await
        .map_err(|error| error_message(error, "请求失败"))?;
    let key = api_key.trim();
    if key.is_empty() {
        return Ok(());
    }
    for _ in 0..20 {
        if client.get_integration(id, None).await.is_ok() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(150)).await;
    }
    client
        .connect_integration_key(
            id,
            &KeyConnectInput {
                key: key.to_owned(),
                answer: None,
                label: None,
            },
        )
        .await
        .map_err(|error| error_message(error, "请求失败"))
}

/// 删除自定义提供商：先移除其凭据，再从配置中删除 `providers.<id>`。
async fn delete_custom_provider(client: &Client, id: &str) -> Result<(), String> {
    let mut credential_ids = Vec::new();
    if let Ok(response) = client.get_integration(id, None).await {
        for connection in response.data.connections {
            if let IntegrationConnection::Credential { id, .. } = connection {
                credential_ids.push(id);
            }
        }
    }
    for credential_id in credential_ids {
        client
            .delete_credential(&credential_id)
            .await
            .map_err(|error| error_message(error, "请求失败"))?;
    }
    let mut providers = BTreeMap::new();
    providers.insert(id.to_owned(), None);
    client
        .update_config(&ConfigPatch {
            providers: Some(providers),
            ..ConfigPatch::default()
        })
        .await
        .map_err(|error| error_message(error, "请求失败"))
}

/// 断开提供商连接：删除该集成下全部凭据连接。
async fn disconnect_provider(client: &Client, integration_id: &str) -> Result<(), String> {
    let response = client
        .get_integration(integration_id, None)
        .await
        .map_err(|error| error_message(error, "请求失败"))?;
    let mut credential_ids = Vec::new();
    for connection in response.data.connections {
        if let IntegrationConnection::Credential { id, .. } = connection {
            credential_ids.push(id);
        }
    }
    if credential_ids.is_empty() {
        return Err("请求失败：未找到可移除的凭据。".to_owned());
    }
    for credential_id in credential_ids {
        client
            .delete_credential(&credential_id)
            .await
            .map_err(|error| error_message(error, "请求失败"))?;
    }
    Ok(())
}

fn probe_error_message(error: client::ClientError) -> String {
    match error {
        client::ClientError::Status { kind, message, .. } => match kind.as_deref() {
            Some("provider.models.auth") => "API 密钥无效或已过期，请检查密钥后重试。".to_owned(),
            Some("provider.models.address") => {
                "该地址没有返回模型列表。请检查地址，OpenAI 兼容接口通常以 /v1 结尾。".to_owned()
            }
            Some("provider.models.timeout") => "请求超时，请检查接口地址后重试。".to_owned(),
            Some("provider.models.connection") => {
                "无法连接该地址，请检查地址以及服务器是否可达。".to_owned()
            }
            _ if message.is_empty() => "无法从该端点列出模型。请手动添加。".to_owned(),
            _ => message,
        },
        _ => "无法从该端点列出模型。请手动添加。".to_owned(),
    }
}

/// 合并所有配置文档中的记忆设置：优先级低的文档先写，缺省字段用默认值。
fn memory_from_entries(entries: &[ConfigEntry]) -> MemorySettings {
    let mut memory = MemorySettings::default();
    for entry in entries {
        let ConfigEntry::Document { info, .. } = entry else {
            continue;
        };
        let Some(config) = &info.memory else {
            continue;
        };
        if let Some(mode) = config.auto_inject {
            memory.auto_inject = match mode {
                MemoryAutoInject::Off => MemoryInjectionMode::Off,
                MemoryAutoInject::Trigger => MemoryInjectionMode::Trigger,
                MemoryAutoInject::Vector => MemoryInjectionMode::Vector,
            };
        }
        if let Some(chars) = config.max_injected_chars {
            memory.max_injected_chars = chars.min(u32::MAX as u64) as u32;
        }
        if let Some(count) = config.max_entries {
            memory.max_entries = count.min(u32::MAX as u64) as u32;
        }
    }
    memory
}

fn send_failure(events: &mpsc::UnboundedSender<BackendEvent>, error: client::ClientError) {
    let _ = events.send(BackendEvent::Failed {
        message: error_message(error, "请求失败"),
    });
}

fn send_action_success(events: &mpsc::UnboundedSender<BackendEvent>, attempt: u32) {
    let _ = events.send(BackendEvent::ActionSucceeded { attempt });
}

fn send_action_failure(
    events: &mpsc::UnboundedSender<BackendEvent>,
    attempt: u32,
    error: client::ClientError,
) {
    let _ = events.send(BackendEvent::ActionFailed {
        attempt,
        error: error_message(error, "请求失败"),
    });
}

fn send_action_error(events: &mpsc::UnboundedSender<BackendEvent>, attempt: u32, message: String) {
    let _ = events.send(BackendEvent::ActionFailed {
        attempt,
        error: message,
    });
}

/// 界面只需展示服务端错误消息本身；空消息与传输错误回退到可读文本。
fn error_message(error: client::ClientError, fallback: &str) -> String {
    match error {
        client::ClientError::Status { message, .. } if !message.is_empty() => message,
        client::ClientError::Status { .. } => fallback.to_owned(),
        other => other.to_string(),
    }
}
