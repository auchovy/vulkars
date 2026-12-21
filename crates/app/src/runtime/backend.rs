// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 后端连接驱动：在进程级 tokio 运行时里通过 `client::Client` 连接 `server`，
//! 把 HTTP 命令与 SSE 事件桥接成 GPUI 可消费的消息通道。
//!
//! 界面层只持有 [`Backend`] 句柄发送命令，并从 [`start`] 返回的接收端读取事件；
//! 网络调用全部留在后台任务里，不阻塞 GPUI 执行器。

use std::sync::OnceLock;
use std::time::Duration;

use client::Client;
use client::EventStream;
use futures_util::StreamExt;
use protocol::config::{ConfigEntry, ConfigPatch, MemoryAutoInject};
use protocol::credential::{CredentialCreateInput, CredentialEntry};
use protocol::event::Event;
use protocol::id::{CredentialId, PermissionId, SessionId};
use protocol::model::{ModelInfo, ModelRef, ProviderInfo};
use protocol::permission::PermissionReply;
use protocol::server::ServerInfo;
use protocol::session::{SessionCreateRequest, SessionInfo, SessionSnapshot};
use tokio::runtime::{Builder, Runtime};
use tokio::sync::mpsc;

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
    LoadSession { session_id: SessionId },
    SubmitPrompt { session_id: SessionId, text: String },
    SwitchModel {
        session_id: SessionId,
        model: ModelRef,
    },
    CancelTurn { session_id: SessionId },
    ResolvePermission {
        session_id: SessionId,
        request_id: PermissionId,
        reply: PermissionReply,
    },
    LoadConfig,
    ListProviders,
    ListCredentials,
    UpdateConfig {
        patch: ConfigPatch,
    },
    CreateCredential {
        input: CredentialCreateInput,
    },
    ActivateCredential {
        id: CredentialId,
    },
    DeleteCredential {
        id: CredentialId,
    },
}

/// 后端任务发回界面的事件。
#[derive(Debug)]
pub enum BackendEvent {
    Connecting,
    Connected { info: ServerInfo },
    Disconnected { error: String },
    Sessions { sessions: Vec<SessionInfo> },
    Models {
        models: Vec<ModelInfo>,
        default: Option<ModelInfo>,
    },
    SessionCreated { session: SessionInfo },
    Snapshot { snapshot: SessionSnapshot },
    PromptAccepted { session_id: SessionId },
    ModelSwitched { session_id: SessionId, model: ModelRef },
    Memory { memory: MemorySettings },
    Providers { providers: Vec<ProviderInfo> },
    Credentials { credentials: Vec<CredentialEntry> },
    Event(Event),
    Failed { message: String },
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
        BackendCommand::ListSessions => match client.list_sessions().await {
            Ok(sessions) => {
                let _ = events.send(BackendEvent::Sessions { sessions });
            }
            Err(error) => send_failure(events, error),
        },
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
        BackendCommand::LoadConfig => match client.get_config(None).await {
            Ok(entries) => {
                let _ = events.send(BackendEvent::Memory {
                    memory: memory_from_entries(&entries),
                });
            }
            Err(error) => send_failure(events, error),
        },
        BackendCommand::ListProviders => match client.list_providers(None).await {
            Ok(response) => {
                let _ = events.send(BackendEvent::Providers {
                    providers: response.data,
                });
            }
            Err(error) => send_failure(events, error),
        },
        BackendCommand::ListCredentials => match client.list_credentials().await {
            Ok(credentials) => {
                let _ = events.send(BackendEvent::Credentials { credentials });
            }
            Err(error) => send_failure(events, error),
        },
        BackendCommand::UpdateConfig { patch } => match client.update_config(&patch).await {
            Ok(()) => refresh_settings(client, events).await,
            Err(error) => send_failure(events, error),
        },
        BackendCommand::CreateCredential { input } => {
            match client.create_credential(&input).await {
                Ok(_) => refresh_providers(client, events).await,
                Err(error) => send_failure(events, error),
            }
        }
        BackendCommand::ActivateCredential { id } => {
            match client.activate_credential(&id).await {
                Ok(()) => refresh_providers(client, events).await,
                Err(error) => send_failure(events, error),
            }
        }
        BackendCommand::DeleteCredential { id } => match client.delete_credential(&id).await {
            Ok(()) => refresh_providers(client, events).await,
            Err(error) => send_failure(events, error),
        },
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
        }
        Err(error) => send_failure(events, error),
    }
    refresh_providers(client, events).await;
    load_models(client, events).await;
}

/// 凭据变更后刷新 provider 列表、凭据列表与模型目录（模型可用性取决于凭据）。
async fn refresh_providers(client: &Client, events: &mpsc::UnboundedSender<BackendEvent>) {
    match client.list_providers(None).await {
        Ok(response) => {
            let _ = events.send(BackendEvent::Providers {
                providers: response.data,
            });
        }
        Err(error) => send_failure(events, error),
    }
    match client.list_credentials().await {
        Ok(credentials) => {
            let _ = events.send(BackendEvent::Credentials { credentials });
        }
        Err(error) => send_failure(events, error),
    }
    load_models(client, events).await;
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
        message: error.to_string(),
    });
}
