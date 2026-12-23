// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 应用根视图：三栏壳层 + 会话页 + 输入区，经 `runtime::backend` 连接 `server`。

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::shell::view::resize::{PanelResize, ResizeEdge, ResizeEvent};
use crate::shell::view::root::{ShellBanner, ShellView};
use gpui::{
    AnyElement, App, Bounds, ClickEvent, ClipboardItem, Context, Entity, Render, Subscription,
    TitlebarOptions, Window, WindowAppearance, WindowBounds, WindowOptions, div, point, prelude::*,
    px, size,
};
use protocol::event::Event;
use protocol::id::{FormId, PermissionId, SessionId};
use protocol::integration::{
    CommandConnectInput, ExternalConnectInput, KeyConnectInput, OAuthCompleteInput,
    OAuthConnectInput,
};
use protocol::message::{ContentPart, Message, SessionMessagesQuery};
use protocol::model::ModelRef;
use protocol::permission::PermissionReply;
use protocol::plugin::PluginLocalEntry;
use protocol::session::{SessionCompactionRequest, SessionInfo, SessionPromptRequest};
use theme::Theme;
use tokio::sync::mpsc;

use crate::composer;
use crate::explore;
use crate::inbox;
use crate::inbox::model::{InboxAction, InboxDecision};
use crate::inbox::screen::InboxEffect;
use crate::knowledge;
use crate::navigation::{Navigation, Route};
use crate::new_session;
use crate::plugin;
use crate::providers::connect::{
    CancelTarget, ConnectDialog, FormAnswer, IntegrationInfo, IntegrationMethod, MethodKind,
    ProviderCatalog, ProviderConnectEffect, ProviderConnectEvent, ProviderConnectStatus,
    ProviderSignIn, SignInKind, connect_methods, protocol_form_answer,
};
use crate::runtime::backend::{self, Backend, BackendCommand, BackendEvent};
use crate::runtime::open_in_browser;
use crate::scheduled;
use crate::servers;
use crate::servers::connect::{ServerConnectEffect, ServerConnectError, ServerConnectEvent};
use crate::session::commands::CommandId;
use crate::session::requests::AutoApproveEffect;
use crate::session::{self, Outgoing};
use crate::settings::model::{ColorScheme, FontSizeStep, ReduceMotion};
use crate::settings::{self, SettingsCommand};
use crate::shell::layout::{LayoutState, MainView, ResizeTarget};
use crate::shell::menu_bar::MenuBar;
use crate::shell::panel_motion::PanelMotion;
use crate::shell::side_panel::SidePanel;
use crate::shell::sidebar;
use crate::shell::view::titlebar::{SessionTitlebarView, render_session as render_titlebar};
use crate::terminal;

enum Connection {
    Connecting,
    Connected,
    Disconnected(String),
}

pub struct VulkarsApp {
    menu_bar: Entity<MenuBar>,
    navigation: Entity<Navigation>,
    sidebar: Entity<sidebar::Sidebar>,
    side_panel: Entity<SidePanel>,
    session: Entity<session::Screen>,
    composer: Entity<composer::Screen>,
    new_session: Entity<new_session::Screen>,
    inbox: Entity<inbox::Screen>,
    scheduled: Entity<scheduled::Screen>,
    explore: Entity<explore::Screen>,
    knowledge: Entity<knowledge::Screen>,
    connect: Entity<servers::ConnectScreen>,
    plugin: Entity<plugin::Screen>,
    settings: Entity<settings::Screen>,
    connect_dialog: Option<Entity<ConnectDialog>>,
    _connect_dialog_subscription: Option<Subscription>,
    /// 递增令牌，使尚未触发的轮询定时器自动失效。
    connect_poll: u64,
    layout: LayoutState,
    /// 侧栏宽度弹簧动画，标题栏左段与侧栏面板共享同一个宽度。
    sidebar_motion: PanelMotion,
    /// 右侧面板宽度弹簧动画，标题栏右侧占位段与面板共享同一个宽度。
    side_panel_motion: PanelMotion,
    terminal: Entity<terminal::Screen>,
    backend: Backend,
    connection: Connection,
    current_session: Option<SessionId>,
    /// 最近一次 `Sessions` 事件返回的会话索引。
    sessions: Vec<SessionInfo>,
    /// 收件箱的跨会话数据源缓存。
    inbox_sources: inbox::source::InboxSources,
    pending_prompt: Option<composer::SubmittedPrompt>,
    /// 尚未创建会话时用户切换的代理，创建成功后补发 `SwitchAgent`。
    pending_agent: Option<String>,
    creating: bool,
    /// 最近一次观察到的输入区提交状态，用于识别用户点击中止按钮。
    composer_submission: composer::SubmissionState,
    /// 当前生效的外观设置，供布局与主题读取。
    appearance: settings::AppearanceSettings,
    /// 平台的减少动态效果初始值，供“跟随系统”恢复。
    system_reduce_motion: bool,
    /// 递增的动作尝试编号，用于 `UpdateSession`/`CompactSession`/`ListQueue`。
    action_attempt: u32,
    error: Option<String>,
    /// 最近一个非设置路由；设置弹窗关闭后恢复到该页面。
    last_route: Route,
    _subscriptions: Vec<Subscription>,
}

impl VulkarsApp {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let (backend, events) = backend::start(backend::server_url());
        let loaded_settings = settings::storage::load_settings();
        let appearance = loaded_settings.appearance.clone();
        let system_reduce_motion = cx.reduce_motion();
        let mut layout = LayoutState::default();
        // 对应 Electron 的 appearance.sidebarOpen 默认开；右侧面板默认关闭。
        layout.set_sidebar_opened(appearance.sidebar_open.unwrap_or(true));
        if let Some(width) = appearance.sidebar_width {
            if width.is_finite() && width > 0. {
                layout.set_sidebar_width(width as f32);
            }
        }
        let sidebar_width = px(layout.sidebar.width);
        let navigation = cx.new(|_| Navigation::new());
        let sidebar_navigation = navigation.clone();
        let sidebar = cx.new(|cx| sidebar::Sidebar::new(sidebar_navigation, sidebar_width, cx));
        let session_navigation = navigation.clone();
        let session = cx.new(|cx| session::Screen::new(cx, session_navigation));
        let composer_navigation = navigation.clone();
        let composer = cx.new(|cx| composer::Screen::new(cx, composer_navigation));
        let settings_navigation = navigation.clone();
        let settings = cx.new(|cx| settings::Screen::new(cx, settings_navigation));
        settings.update(cx, |screen, cx| {
            screen.set_settings(loaded_settings, cx);
        });
        let new_session_navigation = navigation.clone();
        let new_session_composer = composer.clone();
        let new_session = cx.new(move |cx| {
            new_session::Screen::new(cx, new_session_navigation, new_session_composer)
        });
        let inbox_navigation = navigation.clone();
        let inbox = cx.new(|cx| inbox::Screen::new(cx, inbox_navigation));
        let scheduled_navigation = navigation.clone();
        let scheduled = cx.new(|cx| scheduled::Screen::new(cx, scheduled_navigation));
        let explore_navigation = navigation.clone();
        let explore = cx.new(|cx| explore::Screen::new(cx, explore_navigation));
        let knowledge_navigation = navigation.clone();
        let knowledge = cx.new(|cx| knowledge::Screen::new(cx, knowledge_navigation));
        let connect_navigation = navigation.clone();
        let connect = cx.new(|cx| servers::ConnectScreen::new(cx, connect_navigation));
        let plugin_navigation = navigation.clone();
        let plugin = cx.new(|cx| plugin::Screen::new(cx, plugin_navigation));
        let terminal = cx.new(terminal::Screen::new);
        let side_panel = cx.new(|_| SidePanel::new());
        let sidebar_motion = PanelMotion::new(if layout.sidebar.opened {
            layout.sidebar.width
        } else {
            0.
        });
        let side_panel_motion = PanelMotion::new(0.);

        let mut app = Self {
            menu_bar: cx.new(|_| MenuBar::new()),
            navigation,
            sidebar,
            side_panel,
            session,
            composer,
            new_session,
            inbox,
            scheduled,
            explore,
            knowledge,
            connect,
            plugin,
            settings,
            connect_dialog: None,
            _connect_dialog_subscription: None,
            connect_poll: 0,
            layout,
            sidebar_motion,
            side_panel_motion,
            terminal,
            backend,
            connection: Connection::Connecting,
            current_session: None,
            sessions: Vec::new(),
            inbox_sources: inbox::source::InboxSources::default(),
            pending_prompt: None,
            pending_agent: None,
            creating: false,
            composer_submission: composer::SubmissionState::Idle,
            appearance,
            system_reduce_motion,
            action_attempt: 0,
            error: None,
            last_route: Route::NewSession { draft_id: None },
            _subscriptions: Vec::new(),
        };
        app.sync_theme_config();
        app.sync_reduce_motion(cx);
        app.seed_screen_data(cx);
        app.subscribe(cx);
        app.pump(events, cx);
        app
    }

    fn subscribe(&mut self, cx: &mut Context<Self>) {
        let composer = cx.observe(&self.composer, |this, composer, cx| {
            let (submitted, model, agent, submission) = composer.update(cx, |composer, _| {
                (
                    composer.take_submitted(),
                    composer.take_model_request(),
                    composer.take_agent_request(),
                    composer.submission,
                )
            });
            let previous = this.composer_submission;
            this.composer_submission = submission;
            for prompt in submitted {
                this.submit_prompt(prompt, cx);
            }
            if let Some(model) = model {
                this.select_model(model, cx);
            }
            if let Some(agent) = agent {
                this.select_agent(agent, cx);
            }
            // 用户点击停止时输入区从流式/排队回到空闲；服务端仍在跑这一轮，
            // 发出取消请求。所有程序性结束流与路由重置都会先同步 composer_submission，
            // 所以这里只会是用户中止。
            if matches!(
                previous,
                composer::SubmissionState::Streaming | composer::SubmissionState::Queued
            ) && submission == composer::SubmissionState::Idle
            {
                if let Some(session_id) = &this.current_session {
                    this.backend.send(BackendCommand::CancelTurn {
                        session_id: session_id.clone(),
                    });
                }
            }
        });
        let session = cx.observe(&self.session, |this, session, cx| {
            let outgoing = session.update(cx, |screen, _| screen.drain_outgoing());
            this.dispatch_outgoing(outgoing, cx);
        });
        let side_panel = cx.observe(&self.side_panel, |this, side_panel, cx| {
            let (toggle, close) = side_panel.update(cx, |panel, _| {
                (panel.take_toggle_requested(), panel.take_close_requested())
            });
            if toggle {
                this.toggle_side_panel(cx);
            }
            if close {
                this.close_side_panel(cx);
            }
        });
        let inbox = cx.observe(&self.inbox, |this, inbox, cx| {
            let effects = inbox.update(cx, |screen, _| screen.take_effects());
            if !effects.is_empty() {
                this.handle_inbox_effects(effects);
            }
        });
        let connect = cx.observe(&self.connect, |this, connect, cx| {
            let effects = connect.update(cx, |screen, _| screen.take_effects());
            if !effects.is_empty() {
                this.handle_connect_effects(effects, cx);
            }
        });
        let scheduled = cx.observe(&self.scheduled, |this, scheduled, cx| {
            let rejected = scheduled.update(cx, |screen, cx| {
                if screen.pending_create.take().is_some() {
                    screen.finish_create(None, cx);
                    true
                } else {
                    false
                }
            });
            if rejected {
                this.error = Some("定时任务命令尚未接入后端".to_owned());
                cx.notify();
            }
        });
        let navigation = cx.observe(&self.navigation, |this, navigation, cx| {
            let route = navigation.read(cx).route().clone();
            if !matches!(route, Route::Settings { .. }) {
                let previous = std::mem::replace(&mut this.last_route, route.clone());
                this.sync_route(previous, route.clone(), cx);
                this.after_route_change(&route, cx);
            }
            cx.notify();
        });
        let settings = cx.observe(&self.settings, |this, settings, cx| {
            if settings.update(cx, |screen, _| screen.take_close_requested()) {
                this.close_settings(cx);
            }
            let commands = settings.update(cx, |screen, _| screen.take_commands());
            if !commands.is_empty() {
                this.error = None;
            }
            for command in commands {
                match command {
                    SettingsCommand::UpdateConfig(patch) => {
                        this.backend.send(BackendCommand::UpdateConfig { patch });
                    }
                    SettingsCommand::LoadConfig => {
                        this.backend.send(BackendCommand::LoadConfig);
                    }
                    SettingsCommand::RefreshProviders => {
                        this.backend.send(BackendCommand::ListProviders);
                    }
                    SettingsCommand::CreateCredential { attempt, input } => {
                        this.backend
                            .send(BackendCommand::CreateCredential { input, attempt });
                    }
                    SettingsCommand::ActivateCredential { attempt, id } => {
                        this.backend
                            .send(BackendCommand::ActivateCredential { id, attempt });
                    }
                    SettingsCommand::DeleteCredential { attempt, id } => {
                        this.backend
                            .send(BackendCommand::DeleteCredential { id, attempt });
                    }
                    SettingsCommand::UpdateCredential { attempt, id, label } => {
                        this.backend
                            .send(BackendCommand::UpdateCredential { id, label, attempt });
                    }
                    SettingsCommand::ProbeProviderModels { attempt, input } => {
                        this.backend
                            .send(BackendCommand::ProbeProviderModels { input, attempt });
                    }
                    SettingsCommand::SaveCustomProvider {
                        attempt,
                        id,
                        patch,
                        api_key,
                    } => {
                        this.backend.send(BackendCommand::SaveCustomProvider {
                            id,
                            patch,
                            api_key,
                            attempt,
                        });
                    }
                    SettingsCommand::DeleteCustomProvider { attempt, id } => {
                        this.backend
                            .send(BackendCommand::DeleteCustomProvider { id, attempt });
                    }
                    SettingsCommand::DisconnectProvider {
                        attempt,
                        integration_id,
                    } => {
                        this.backend.send(BackendCommand::DisconnectProvider {
                            integration_id,
                            attempt,
                        });
                    }
                    SettingsCommand::OpenConnect {
                        provider_id,
                        provider_name,
                    } => {
                        this.open_connect(provider_id, provider_name, cx);
                    }
                }
            }
            let appearance = settings.read(cx).settings().appearance.clone();
            if appearance != this.appearance {
                this.appearance = appearance;
                this.apply_appearance(cx);
            }
        });
        self._subscriptions = vec![
            composer, session, side_panel, inbox, connect, scheduled, navigation, settings,
        ];
    }

    fn seed_screen_data(&mut self, cx: &mut Context<Self>) {
        self.set_new_session_projects(cx);
        let (name, directory) = working_project();
        self.scheduled.update(cx, |screen, cx| {
            screen.set_tasks(Vec::new(), cx);
            screen.set_projects(vec![scheduled::model::ProjectOption { directory, name }]);
            cx.notify();
        });
        self.knowledge
            .update(cx, |screen, cx| screen.set_libraries(Vec::new(), cx));
        self.explore.update(cx, |screen, cx| {
            screen.set_installed_plugins(Vec::new(), cx);
            screen.set_installed_skills(Vec::new(), cx);
            screen.set_catalog_plugins(Vec::new(), cx);
            screen.set_catalog_skills(Vec::new(), cx);
        });
    }

    fn set_new_session_projects(&mut self, cx: &mut Context<Self>) {
        let (name, directory) = working_project();
        self.new_session.update(cx, |screen, cx| {
            screen.set_projects(vec![new_session::ProjectOption { name, directory }], cx);
        });
    }

    fn pump(&mut self, mut events: mpsc::UnboundedReceiver<BackendEvent>, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            while let Some(event) = events.recv().await {
                if this
                    .update(cx, |app, cx| app.handle_event(event, cx))
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
    }

    fn handle_event(&mut self, event: BackendEvent, cx: &mut Context<Self>) {
        match event {
            BackendEvent::Connecting => {
                self.connection = Connection::Connecting;
                self.error = None;
                cx.notify();
            }
            BackendEvent::Connected { .. } => {
                self.connection = Connection::Connected;
                self.error = None;
                self.set_new_session_projects(cx);
                self.backend.send(BackendCommand::ListSessions);
                self.backend.send(BackendCommand::ListModels);
                self.backend.send(BackendCommand::LoadConfig);
                self.backend.send(BackendCommand::ListProviders);
                self.backend.send(BackendCommand::ListCredentials);
                self.backend.send(BackendCommand::ListIntegrations);
                self.backend.send(BackendCommand::ListCommands);
                self.backend.send(BackendCommand::ListAgents);
                self.request_plugins();
                if let Some(current) = &self.current_session {
                    // 重连后重新同步当前会话，补齐断线期间遗漏的事件。
                    self.load_session(current.clone());
                }
                self.request_inbox(cx);
                cx.notify();
            }
            BackendEvent::Disconnected { error } => {
                self.connection = Connection::Disconnected(error);
                cx.notify();
            }
            BackendEvent::Sessions { sessions } => {
                self.sessions = sessions.clone();
                self.set_sidebar_sessions(sessions, cx);
                self.sync_inbox(cx);
            }
            BackendEvent::Models { models, default } => {
                self.settings.update(cx, |screen, cx| {
                    screen.set_models(models.clone(), cx);
                });
                self.composer.update(cx, |composer, cx| {
                    composer.set_models(models, default, cx);
                });
                self.sync_composer_status(cx);
            }
            BackendEvent::SessionCreated { session } => {
                self.creating = false;
                if let Some(agent) = self.pending_agent.take() {
                    self.backend.send(BackendCommand::SwitchAgent {
                        session_id: session.id.clone(),
                        agent,
                    });
                }
                self.open_session(session.id, cx);
                self.backend.send(BackendCommand::ListSessions);
            }
            BackendEvent::Snapshot { snapshot } => {
                let session_id = snapshot.session.id.clone();
                if self.current_session.as_ref() != Some(&session_id) {
                    return;
                }
                self.session.update(cx, |screen, cx| {
                    screen.load_snapshot(&snapshot);
                    cx.notify();
                });
                self.sync_composer_status(cx);
                self.error = None;
                let attempt = self.next_attempt();
                self.backend.send(BackendCommand::ListForms {
                    session_id: Some(session_id.clone()),
                    attempt,
                });
                let attempt = self.next_attempt();
                self.backend.send(BackendCommand::ListQueue {
                    session_id: session_id.clone(),
                    attempt,
                });
                // 快照替换了会话，上一份流式/排队状态不再可信；程序性回到空闲。
                if matches!(
                    self.composer.read(cx).submission,
                    composer::SubmissionState::Streaming | composer::SubmissionState::Queued
                ) {
                    self.composer_submission = composer::SubmissionState::Idle;
                    self.composer.update(cx, |composer, cx| composer.stop(cx));
                }
                if let Some(prompt) = self.pending_prompt.take() {
                    // 重试路径可能在失败时已把输入区恢复为空闲，发送提示词前重新置为提交中。
                    if self.composer.read(cx).submission == composer::SubmissionState::Idle {
                        self.composer_submission = composer::SubmissionState::Submitting;
                        self.composer.update(cx, |composer, cx| {
                            composer.submission = composer::SubmissionState::Submitting;
                            cx.notify();
                        });
                    }
                    self.send_prompt(session_id, prompt);
                }
                cx.notify();
            }
            BackendEvent::PromptAccepted { session_id } => {
                if self.current_session.as_ref() != Some(&session_id) {
                    return;
                }
                self.error = None;
                self.composer_submission = self.composer.read(cx).submission.on_accepted();
                self.composer
                    .update(cx, |composer, cx| composer.accept_submission(cx));
            }
            BackendEvent::ModelSwitched { session_id, model } => {
                if self.current_session.as_ref() == Some(&session_id) {
                    self.composer.update(cx, |composer, cx| {
                        composer.apply_model(&model, cx);
                    });
                    self.sync_composer_status(cx);
                }
            }
            BackendEvent::Memory { memory } => {
                self.settings
                    .update(cx, |screen, cx| screen.set_memory(memory, cx));
                cx.notify();
            }
            BackendEvent::Providers { providers } => {
                self.settings
                    .update(cx, |screen, cx| screen.set_providers(providers.clone(), cx));
                self.composer
                    .update(cx, |screen, cx| screen.set_providers(providers, cx));
                cx.notify();
            }
            BackendEvent::Credentials { credentials } => {
                self.settings
                    .update(cx, |screen, cx| screen.set_credentials(credentials, cx));
                cx.notify();
            }
            BackendEvent::ProvidersFailed { error } => {
                self.settings
                    .update(cx, |screen, cx| screen.set_providers_failed(error, cx));
                cx.notify();
            }
            BackendEvent::CredentialsFailed { error } => {
                self.settings
                    .update(cx, |screen, cx| screen.set_credentials_failed(error, cx));
                cx.notify();
            }
            BackendEvent::ConfigEntries { entries } => {
                self.settings
                    .update(cx, |screen, cx| screen.set_config_entries(entries, cx));
                cx.notify();
            }
            BackendEvent::ConfigFailed { error } => {
                self.settings
                    .update(cx, |screen, cx| screen.set_config_failed(error, cx));
                cx.notify();
            }
            BackendEvent::Integrations { integrations } => {
                self.settings
                    .update(cx, |screen, cx| screen.set_integrations(integrations, cx));
                cx.notify();
            }
            BackendEvent::IntegrationsFailed { error } => {
                self.settings
                    .update(cx, |screen, cx| screen.set_integrations_failed(error, cx));
                cx.notify();
            }
            BackendEvent::ProviderModels { attempt, entries } => {
                self.settings.update(cx, |screen, cx| {
                    screen.apply_provider_models(attempt, entries, cx);
                });
                cx.notify();
            }
            BackendEvent::ProviderModelsFailed { attempt, message } => {
                self.settings.update(cx, |screen, cx| {
                    screen.apply_provider_models_failed(attempt, message, cx);
                });
                cx.notify();
            }
            BackendEvent::IntegrationLoaded {
                attempt,
                integration,
            } => {
                let catalog = match integration {
                    Some(integration) => {
                        let integration: IntegrationInfo = integration.into();
                        let methods = connect_methods(&integration);
                        ProviderCatalog {
                            integration: Some(integration),
                            methods,
                        }
                    }
                    None => ProviderCatalog {
                        integration: None,
                        methods: vec![IntegrationMethod::key("Manually enter API Key")],
                    },
                };
                self.dispatch_connect_event(
                    ProviderConnectEvent::IntegrationLoaded {
                        attempt,
                        catalog,
                        manual: false,
                    },
                    cx,
                );
            }
            BackendEvent::IntegrationStartFailed { attempt, error } => {
                self.dispatch_connect_event(
                    ProviderConnectEvent::StartFailed { attempt, error },
                    cx,
                );
            }
            BackendEvent::OAuthStarted {
                attempt,
                authorization,
            } => {
                self.dispatch_connect_event(
                    ProviderConnectEvent::OauthStarted {
                        attempt,
                        authorization: authorization.into(),
                    },
                    cx,
                );
            }
            BackendEvent::CommandStarted { attempt, command } => {
                self.dispatch_connect_event(
                    ProviderConnectEvent::CommandStarted {
                        attempt,
                        command: command.into(),
                    },
                    cx,
                );
            }
            BackendEvent::IntegrationExternalSaved { attempt } => {
                self.dispatch_connect_event(ProviderConnectEvent::ExternalSaved { attempt }, cx);
            }
            BackendEvent::IntegrationPolled { attempt, outcome } => {
                self.dispatch_connect_event(ProviderConnectEvent::Polled { attempt, outcome }, cx);
            }
            BackendEvent::IntegrationSubmitted { attempt } => {
                self.dispatch_connect_event(ProviderConnectEvent::SubmitSucceeded { attempt }, cx);
            }
            BackendEvent::IntegrationSubmitFailed { attempt, error } => {
                self.dispatch_connect_event(
                    ProviderConnectEvent::SubmitFailed { attempt, error },
                    cx,
                );
            }
            BackendEvent::IntegrationRefreshed { attempt } => {
                self.dispatch_connect_event(ProviderConnectEvent::RefreshSucceeded { attempt }, cx);
            }
            BackendEvent::Event(event) => self.apply_event(event, cx),
            BackendEvent::Failed { message } => {
                if self.creating {
                    self.creating = false;
                    self.pending_prompt = None;
                }
                self.error = Some(message);
                // 提交失败时把输入区从“提交中”恢复，避免一直卡住；先同步观察值，
                // 防止程序性恢复被输入区观察器误判为用户点击停止。
                if self.composer.read(cx).submission == composer::SubmissionState::Submitting {
                    self.composer_submission = composer::SubmissionState::Idle;
                    self.composer.update(cx, |composer, cx| composer.stop(cx));
                }
                cx.notify();
            }
            BackendEvent::SessionUpdated { session_id, .. } => {
                if self.current_session.as_ref() == Some(&session_id) {
                    cx.notify();
                }
                self.backend.send(BackendCommand::ListSessions);
            }
            BackendEvent::AgentSwitched { session_id, .. } => {
                if self.current_session.as_ref() == Some(&session_id) {
                    cx.notify();
                }
            }
            BackendEvent::ActionSucceeded { attempt } => {
                let _ = self.settings.update(cx, |screen, cx| {
                    screen.handle_action_result(attempt, None, cx)
                });
                cx.notify();
            }
            BackendEvent::ActionFailed { attempt, error } => {
                let page_error = error.clone();
                let consumed = self.settings.update(cx, |screen, cx| {
                    screen.handle_action_result(attempt, Some(page_error), cx)
                });
                if !consumed {
                    self.error = Some(error);
                }
                cx.notify();
            }
            BackendEvent::SessionCompacted {
                attempt,
                session_id,
                queue,
            } => {
                let _ = (attempt, queue);
                self.error = None;
                if self.current_session.as_ref() == Some(&session_id) {
                    self.load_session(session_id);
                }
                self.backend.send(BackendCommand::ListSessions);
                cx.notify();
            }
            BackendEvent::QueueListed {
                attempt,
                session_id,
                items,
            } => {
                let _ = attempt;
                if self.current_session.as_ref() == Some(&session_id) {
                    self.session.update(cx, |screen, cx| {
                        screen.set_queue(&session_id, items);
                        cx.notify();
                    });
                }
            }
            BackendEvent::QueueUpdated {
                session_id, ..
            }
            | BackendEvent::QueueCancelled { session_id, .. } => {
                if self.current_session.as_ref() == Some(&session_id) {
                    let attempt = self.next_attempt();
                    self.backend.send(BackendCommand::ListQueue {
                        session_id,
                        attempt,
                    });
                }
            }
            BackendEvent::FormsListed {
                attempt,
                session_id,
                forms,
            } => {
                let _ = attempt;
                match session_id {
                    Some(session_id) if self.current_session.as_ref() == Some(&session_id) => {
                        self.session.update(cx, |screen, cx| {
                            screen.replace_forms(forms);
                            cx.notify();
                        });
                    }
                    Some(_) => {}
                    None => {
                        self.inbox_sources.set_forms(forms);
                        self.sync_inbox(cx);
                    }
                }
            }
            BackendEvent::PermissionRequests { attempt, requests } => {
                let _ = attempt;
                self.inbox_sources.set_permissions(requests);
                self.sync_inbox(cx);
            }
            BackendEvent::Commands { commands } => {
                let commands = commands
                    .into_iter()
                    .filter(|command| !command.name.trim().is_empty())
                    .map(|command| {
                        composer::Suggestion::command(
                            &format!("/{}", command.name),
                            command.description.as_deref().unwrap_or_default(),
                        )
                    })
                    .collect();
                self.composer
                    .update(cx, |composer, cx| composer.set_commands(commands, cx));
            }
            BackendEvent::Agents { agents } => {
                self.composer
                    .update(cx, |composer, cx| composer.set_agents(agents, cx));
            }
            BackendEvent::Shells { .. } => {}
            BackendEvent::SessionContextLoaded {
                session_id,
                messages,
            } => {
                if self.current_session.as_ref() == Some(&session_id) {
                    self.apply_session_context(&messages, cx);
                }
            }
            BackendEvent::SessionDiffLoaded { .. } => {}
            BackendEvent::SessionMessagesLoaded {
                session_id,
                cursor,
                response,
            } => {
                if self.current_session.as_ref() == Some(&session_id) {
                    self.session.update(cx, |screen, cx| {
                        screen.apply_messages_page(cursor, response);
                        cx.notify();
                    });
                    self.sync_composer_status(cx);
                }
            }
            BackendEvent::SessionMessagesFailed { session_id, cursor } => {
                if self.current_session.as_ref() == Some(&session_id) {
                    self.session.update(cx, |screen, _| {
                        screen.fail_messages_page(cursor);
                    });
                }
            }
            BackendEvent::Plugins { plugins, .. } => {
                self.explore.update(cx, |screen, cx| {
                    screen.set_installed_plugins(plugins, cx);
                });
            }
            BackendEvent::LocalPlugins { plugins, .. }
            | BackendEvent::CatalogPlugins { plugins, .. } => {
                let catalog: Vec<explore::catalog::CatalogPlugin> =
                    plugins.into_iter().map(catalog_plugin_from_entry).collect();
                self.explore.update(cx, |screen, cx| {
                    screen.set_catalog_plugins(catalog, cx);
                });
            }
            BackendEvent::PluginsChecked { plugins, .. } => {
                self.explore.update(cx, |screen, cx| {
                    screen.set_installed_plugins(plugins, cx);
                });
            }
            BackendEvent::PluginInstalled { .. }
            | BackendEvent::PluginUninstalled { .. }
            | BackendEvent::PluginReloaded { .. }
            | BackendEvent::PluginRuntimeRetried { .. }
            | BackendEvent::PluginsUpdated { .. } => {
                self.request_plugins();
            }
            BackendEvent::PluginInbox { attempt, items } => {
                let _ = attempt;
                self.inbox_sources.set_plugins(items);
                self.sync_inbox(cx);
            }
            BackendEvent::PluginInboxPublished { .. }
            | BackendEvent::PluginInboxMarked { .. }
            | BackendEvent::PluginInboxDeleted { .. } => {
                let attempt = self.next_attempt();
                self.backend.send(BackendCommand::ListPluginInbox { attempt });
            }
            BackendEvent::PluginReadme { .. } | BackendEvent::PluginGui { .. } => {}
        }
    }

    fn apply_event(&mut self, event: Event, cx: &mut Context<Self>) {
        let ended = match &event {
            Event::TurnCompleted { session_id, .. }
            | Event::TurnFailed { session_id, .. }
            | Event::TurnCancelled { session_id, .. }
            | Event::ExecutionSucceeded { session_id }
            | Event::ExecutionFailed { session_id, .. }
            | Event::ExecutionInterrupted { session_id, .. } => Some(session_id.clone()),
            _ => None,
        };
        let status_event = matches!(
            event,
            Event::MessageAppended { .. }
                | Event::StepStarted { .. }
                | Event::StepEnded { .. }
                | Event::ToolStarted { .. }
                | Event::ToolCompleted { .. }
                | Event::ToolSuccess { .. }
                | Event::ToolFailed { .. }
                | Event::TurnCompleted { .. }
                | Event::TurnFailed { .. }
                | Event::TurnCancelled { .. }
        );
        let outgoing = self.session.update(cx, |screen, cx| {
            screen.push_event(&event);
            cx.notify();
            screen.drain_outgoing()
        });
        self.dispatch_outgoing(outgoing, cx);
        if status_event {
            self.sync_composer_status(cx);
        }
        if ended.as_ref().is_some() && ended == self.current_session {
            self.composer_submission = self.composer.read(cx).submission.on_stream_finished();
            self.composer.update(cx, |composer, cx| {
                composer.finish_stream(cx);
            });
        }
        match &event {
            Event::PermissionRequested { request } => {
                self.inbox_sources.add_permission(request.clone());
                self.sync_inbox(cx);
            }
            Event::PermissionResolved { request_id, .. } => {
                self.inbox_sources.remove_permission(request_id);
                self.sync_inbox(cx);
            }
            Event::FormCreated { form } => {
                self.inbox_sources.add_form(form.clone());
                self.sync_inbox(cx);
            }
            Event::FormReplied { id, .. } | Event::FormCancelled { id, .. } => {
                self.inbox_sources.remove_form(id);
                self.sync_inbox(cx);
            }
            Event::TurnFailed { session_id, .. } | Event::ExecutionFailed { session_id, .. } => {
                self.inbox_sources.record_failure(session_id.clone());
                self.sync_inbox(cx);
            }
            Event::TurnStarted { session_id, .. }
            | Event::ExecutionStarted { session_id }
            | Event::TurnCompleted { session_id, .. }
            | Event::ExecutionSucceeded { session_id }
            | Event::ExecutionInterrupted { session_id, .. } => {
                self.inbox_sources.clear_failure(session_id);
                self.sync_inbox(cx);
            }
            Event::ModelUpdated {} => {
                self.backend.send(BackendCommand::ListModels);
            }
            Event::ProviderUpdated {}
            | Event::CredentialUpdated {}
            | Event::IntegrationUpdated {} => {
                self.backend.send(BackendCommand::ListProviders);
                self.backend.send(BackendCommand::ListCredentials);
                self.backend.send(BackendCommand::ListIntegrations);
                self.backend.send(BackendCommand::ListModels);
            }
            _ => {}
        }
    }

    fn ensure_session(&mut self, cx: &mut Context<Self>) {
        if self.current_session.is_some() || self.creating {
            return;
        }
        self.creating = true;
        // 协议 `SessionCreateRequest` 没有项目/目录字段，这里读取选中项目
        // 只用于确认当前选择，无法随请求发送给后端。
        let _projects = self.new_session.read(cx).selected_project().cloned();
        let model = self.composer.read(cx).selected_model();
        self.backend
            .send(BackendCommand::CreateSession { title: None, model });
    }

    /// 把当前会话的统计、token 用量与上下文预算同步到输入区底部状态行。
    fn sync_composer_status(&mut self, cx: &mut Context<Self>) {
        let Some(session_id) = self.current_session.clone() else {
            self.composer.update(cx, |composer, cx| {
                composer.set_status(composer::ComposerStatusView::default(), cx);
            });
            return;
        };
        let (stats, tokens, snapshot) = {
            let screen = self.session.read(cx);
            let model = screen.model();
            let loaded = model
                .info
                .as_ref()
                .is_some_and(|info| info.id == session_id);
            if loaded {
                (model.stats, model.usage, model.context_snapshot())
            } else {
                (Default::default(), Default::default(), None)
            }
        };
        let context = snapshot.and_then(|snapshot| {
            let (limit, output_limit) = self
                .composer
                .read(cx)
                .model_limits(&snapshot.provider_id, &snapshot.model_id)?;
            let split = composer::StatusPromptChars {
                system: snapshot.split.system,
                history: snapshot.split.history,
                tool_results: snapshot.split.tool_results,
            };
            composer::context_status_view(limit, output_limit, snapshot.prompt_tokens, split)
        });
        self.composer.update(cx, |composer, cx| {
            composer.set_status(
                composer::ComposerStatusView {
                    stats,
                    tokens,
                    context,
                },
                cx,
            );
        });
    }

    fn open_session(&mut self, session_id: SessionId, cx: &mut Context<Self>) {
        let server = backend::server_url();
        let route_id = session_id.as_str().to_owned();
        self.current_session = Some(session_id.clone());
        self.navigation.update(cx, |navigation, cx| {
            navigation.navigate(
                Route::Session {
                    server,
                    session_id: route_id,
                },
                cx,
            );
        });
        self.load_session(session_id);
        cx.notify();
    }

    fn load_session(&mut self, session_id: SessionId) {
        self.backend.send(BackendCommand::LoadSession {
            session_id: session_id.clone(),
        });
        self.backend.send(BackendCommand::SessionContext {
            session_id: session_id.clone(),
        });
        self.backend.send(BackendCommand::SessionDiff {
            session_id,
            from: None,
            to: None,
        });
    }

    fn next_attempt(&mut self) -> u32 {
        self.action_attempt = self.action_attempt.wrapping_add(1);
        self.action_attempt
    }

    fn request_plugins(&mut self) {
        let attempt = self.next_attempt();
        self.backend.send(BackendCommand::ListPlugins { attempt });
        self.backend.send(BackendCommand::LocalPlugins { attempt });
        self.backend
            .send(BackendCommand::CatalogPlugins { attempt });
    }

    fn request_inbox(&mut self, cx: &mut Context<Self>) {
        // 收件箱是跨会话待办页，数据源与当前会话的运行中队列无关。
        self.inbox
            .update(cx, |screen, cx| screen.set_loading(true, cx));
        let attempt = self.next_attempt();
        self.backend
            .send(BackendCommand::ListPermissionRequests { attempt });
        let attempt = self.next_attempt();
        self.backend.send(BackendCommand::ListForms {
            session_id: None,
            attempt,
        });
        let attempt = self.next_attempt();
        self.backend.send(BackendCommand::ListPluginInbox { attempt });
    }

    /// 数据源或会话元数据变化后重新投影收件箱条目。
    fn sync_inbox(&mut self, cx: &mut Context<Self>) {
        let items = self.inbox_sources.items(&self.sessions);
        let plugin_seen = self.inbox_sources.plugin_seen();
        self.inbox.update(cx, |screen, cx| {
            screen.set_plugin_seen(&plugin_seen, cx);
            screen.set_items(items, cx);
            screen.set_loading(false, cx);
        });
    }

    /// 按快捷键调整界面与正文字号；`Reset` 回到默认档位。
    pub(crate) fn step_font_size(&mut self, step: FontSizeStep, cx: &mut Context<Self>) {
        self.settings.update(cx, |screen, cx| {
            screen.step_font_size(step);
            cx.notify();
        });
    }

    fn apply_appearance(&mut self, cx: &mut Context<Self>) {
        self.sync_theme_config();
        self.sync_reduce_motion(cx);
        if let Some(open) = self.appearance.sidebar_open {
            self.layout.set_sidebar_opened(open);
        }
        if let Some(width) = self.appearance.sidebar_width {
            if width.is_finite() && width > 0. {
                self.layout.set_sidebar_width(width as f32);
                self.sync_panel_widths(cx);
            }
        }
        cx.notify();
    }

    /// 把配色方案、字体族与字号写入全局主题配置，供各屏幕的
    /// `Theme::from_appearance` 读取。
    fn sync_theme_config(&self) {
        let mode = match self.appearance.color_scheme {
            ColorScheme::Light => Some(theme::ThemeMode::Light),
            ColorScheme::Dark => Some(theme::ThemeMode::Dark),
            ColorScheme::System => None,
        };
        theme::set_config(theme::ThemeConfig {
            mode,
            sans: self.appearance.sans.clone(),
            mono: self.appearance.mono.clone(),
            ui_size: self.appearance.ui_font_size as f32,
            base_size: self.appearance.font_size as f32,
        });
    }

    /// 把减少动态效果设置同步到 GPUI 的全局开关，动画组件会自动遵守。
    fn sync_reduce_motion(&self, cx: &mut Context<Self>) {
        let reduce_motion = match self.appearance.reduce_motion {
            ReduceMotion::Always => true,
            ReduceMotion::Never => false,
            ReduceMotion::System => self.system_reduce_motion,
        };
        cx.set_reduce_motion(reduce_motion);
    }

    fn theme(&self, appearance: WindowAppearance) -> Theme {
        let mut theme = Theme::from_appearance(appearance);
        if let Some(width) = self.appearance.sidebar_width {
            if width.is_finite() && width > 0. {
                theme.layout.sidebar_width = px(width as f32);
            }
        }
        theme
    }

    fn handle_inbox_effects(&mut self, effects: Vec<InboxEffect>) {
        for effect in effects {
            match effect {
                InboxEffect::Resolve { item, decision } => match item.action {
                    InboxAction::Permission {
                        session_id,
                        request_id,
                    } => {
                        let reply = match decision {
                            InboxDecision::Once => PermissionReply::Once,
                            InboxDecision::Always => PermissionReply::Always,
                            InboxDecision::Reject => PermissionReply::Reject,
                            InboxDecision::Answered | InboxDecision::Dismissed => continue,
                        };
                        self.backend.send(BackendCommand::ResolvePermission {
                            session_id: SessionId::from(session_id),
                            request_id: PermissionId::from(request_id),
                            reply,
                        });
                    }
                    InboxAction::Form {
                        session_id,
                        form_id,
                    } => {
                        if !matches!(decision, InboxDecision::Dismissed) {
                            continue;
                        }
                        let attempt = self.next_attempt();
                        self.backend.send(BackendCommand::CancelForm {
                            session_id: SessionId::from(session_id),
                            form_id: FormId::from(form_id),
                            message: None,
                            attempt,
                        });
                    }
                    _ => {}
                },
                InboxEffect::Delete { item } => {
                    if let InboxAction::Plugin { inbox_id, .. } = item.action {
                        let attempt = self.next_attempt();
                        self.backend.send(BackendCommand::DeletePluginInbox {
                            id: inbox_id,
                            attempt,
                        });
                    }
                }
                InboxEffect::MarkPlugin { id } => {
                    let attempt = self.next_attempt();
                    self.backend
                        .send(BackendCommand::MarkPluginInbox { id, attempt });
                }
            }
        }
    }

    fn select_agent(&mut self, agent: String, cx: &mut Context<Self>) {
        if let Some(session_id) = self.current_session.clone() {
            self.backend
                .send(BackendCommand::SwitchAgent { session_id, agent });
        } else {
            self.pending_agent = Some(agent);
            cx.notify();
        }
    }

    fn apply_session_context(&mut self, messages: &[Message], cx: &mut Context<Self>) {
        let mut seen = BTreeSet::new();
        let mut items = Vec::new();
        for message in messages {
            for part in &message.parts {
                if let ContentPart::File { uri, name, .. } = part {
                    if !seen.insert(uri.clone()) {
                        continue;
                    }
                    let label = name
                        .as_deref()
                        .filter(|name| !name.trim().is_empty())
                        .unwrap_or(uri);
                    items.push(composer::Suggestion::file(label, uri));
                }
            }
        }
        self.composer
            .update(cx, |composer, cx| composer.set_context_items(items, cx));
    }

    fn after_route_change(&mut self, route: &Route, cx: &mut Context<Self>) {
        match route {
            Route::Inbox => self.request_inbox(cx),
            Route::Session { .. } => {}
            _ => {}
        }
    }

    /// 侧栏等导航入口改变路由后，把会话状态与路由对齐。
    ///
    /// 新会话页与会话页共用同一个输入区；只有从一个不同域的路由进入
    /// NewSession 时才清空草稿，避免设置弹窗关闭时丢掉正在输入的内容。
    fn sync_route(&mut self, previous: Route, route: Route, cx: &mut Context<Self>) {
        match route {
            Route::NewSession { .. } => {
                self.current_session = None;
                if matches!(previous, Route::NewSession { .. }) {
                    return;
                }
                // 创建请求仍在途时不复位 creating，避免重复发出 CreateSession；
                // 该标记由 SessionCreated 或 Failed 复位。
                self.pending_prompt = None;
                self.composer_submission = composer::SubmissionState::Idle;
                self.composer.update(cx, |composer, cx| composer.reset(cx));
            }
            Route::Session { session_id, .. } => {
                let session_id = SessionId::from(session_id);
                if self.current_session.as_ref() == Some(&session_id) {
                    return;
                }
                // 切换到另一个会话时丢弃上一会话的草稿、待发提示词与流式/排队状态，
                // 避免旧提交发到新会话；同步观察值，避免这次程序性重置被停止检测误判为用户取消。
                self.pending_prompt = None;
                self.composer_submission = composer::SubmissionState::Idle;
                self.composer.update(cx, |composer, cx| composer.reset(cx));
                self.current_session = Some(session_id.clone());
                self.load_session(session_id);
                self.sync_composer_status(cx);
            }
            _ => {}
        }
    }

    fn set_sidebar_sessions(&mut self, mut sessions: Vec<SessionInfo>, cx: &mut Context<Self>) {
        sessions.sort_by(|left, right| right.updated_at.cmp(&left.updated_at));
        let server = backend::server_url();
        let label = server
            .trim_start_matches("http://")
            .trim_start_matches("https://")
            .trim_end_matches('/')
            .to_owned();
        let rows: Vec<sidebar::SidebarSession> = sessions
            .into_iter()
            .map(|session| {
                let title = session.title.unwrap_or_else(|| "新会话".to_owned());
                sidebar::SidebarSession::new(server.clone(), session.id.as_str().to_owned(), title)
            })
            .collect();
        let projects = if rows.is_empty() {
            Vec::new()
        } else {
            vec![sidebar::SidebarProject::new(server, label).with_sessions(rows)]
        };
        let model = sidebar::SidebarModel {
            account_name: None,
            reconnecting: matches!(
                self.connection,
                Connection::Connecting | Connection::Disconnected(_)
            ),
            projects,
        };
        self.sidebar
            .update(cx, |sidebar, cx| sidebar.set_model(model, cx));
    }

    fn submit_prompt(&mut self, prompt: composer::SubmittedPrompt, cx: &mut Context<Self>) {
        if !prompt.has_files() {
            let context = self.session.read(cx).command_context();
            if let Some(id) = session::commands::parse_slash(&prompt.text, &context) {
                self.session
                    .update(cx, |screen, cx| screen.handle_command(id, cx));
                self.composer_submission = composer::SubmissionState::Idle;
                self.composer.update(cx, |composer, cx| composer.stop(cx));
                cx.notify();
                return;
            }
        }
        match &self.current_session {
            Some(session_id) => {
                self.send_prompt(session_id.clone(), prompt);
            }
            None => {
                self.pending_prompt = Some(prompt);
                self.ensure_session(cx);
                cx.notify();
            }
        }
    }

    fn send_prompt(&mut self, session_id: SessionId, prompt: composer::SubmittedPrompt) {
        if !prompt.has_files() {
            self.backend.send(BackendCommand::SubmitPrompt {
                session_id,
                text: prompt.text,
            });
            return;
        }
        let files = prompt.file_values();
        self.backend.send(BackendCommand::SubmitPromptRequest {
            session_id,
            request: SessionPromptRequest {
                text: prompt.text,
                files: Some(files),
                ..Default::default()
            },
        });
    }

    /// 把剪贴板内容粘贴到输入区。
    pub(crate) fn paste_composer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.composer.read(cx).is_focused(window) {
            return;
        }
        self.composer
            .update(cx, |composer, cx| composer.paste_clipboard(window, cx));
        cx.notify();
    }

    fn select_model(&mut self, model: ModelRef, cx: &mut Context<Self>) {
        match &self.current_session {
            Some(session_id) => {
                self.backend.send(BackendCommand::SwitchModel {
                    session_id: session_id.clone(),
                    model,
                });
            }
            None => {
                self.composer.update(cx, |composer, cx| {
                    composer.apply_model(&model, cx);
                });
            }
        }
    }

    fn dispatch_outgoing(&mut self, outgoing: Vec<Outgoing>, cx: &mut Context<Self>) {
        for item in outgoing {
            match item {
                Outgoing::Permission(decision) => {
                    self.backend.send(BackendCommand::ResolvePermission {
                        session_id: decision.session_id,
                        request_id: decision.request_id,
                        reply: decision.reply,
                    });
                }
                Outgoing::AutoApprove { request_id, effect } => match effect {
                    AutoApproveEffect::Reply { session_id, .. } => {
                        self.backend.send(BackendCommand::ResolvePermission {
                            session_id,
                            request_id,
                            reply: PermissionReply::Once,
                        });
                    }
                    AutoApproveEffect::ScheduleRetry { .. } => {
                        // 后端尚未回传权限回复成功/失败结果，无法驱动自动审批重试状态机。
                        self.error =
                            Some("自动审批重试尚未接入：后端缺少权限回复结果事件".to_owned());
                        cx.notify();
                    }
                    AutoApproveEffect::CancelRetry => {}
                },
                Outgoing::Form(reply) => {
                    let attempt = self.next_attempt();
                    self.backend.send(BackendCommand::ReplyForm {
                        session_id: reply.session_id,
                        form_id: reply.form_id,
                        answer: reply.answer,
                        attempt,
                    });
                }
                Outgoing::FormCancel { session_id, form_id } => {
                    let attempt = self.next_attempt();
                    self.backend.send(BackendCommand::CancelForm {
                        session_id,
                        form_id,
                        message: None,
                        attempt,
                    });
                }
                Outgoing::QueueUpdate {
                    session_id,
                    queue_id,
                    delivery,
                } => {
                    let attempt = self.next_attempt();
                    self.backend.send(BackendCommand::UpdateQueue {
                        session_id,
                        queue_id,
                        delivery,
                        attempt,
                    });
                }
                Outgoing::QueueCancel {
                    session_id,
                    queue_id,
                } => {
                    let attempt = self.next_attempt();
                    self.backend.send(BackendCommand::CancelQueue {
                        session_id,
                        queue_id,
                        attempt,
                    });
                }
                Outgoing::Command(id) => match id {
                    CommandId::New => {
                        self.navigation.update(cx, |navigation, cx| {
                            navigation.navigate(Route::NewSession { draft_id: None }, cx);
                        });
                    }
                    CommandId::ToggleAutoApprove => {
                        self.session.update(cx, |screen, cx| {
                            let enabled = !screen.command_context().auto_approve;
                            screen.set_auto_approve(enabled);
                            cx.notify();
                        });
                    }
                    CommandId::Pin => {
                        self.session.update(cx, |screen, cx| {
                            let pinned = !screen.command_context().pinned;
                            screen.set_pinned(pinned);
                            cx.notify();
                        });
                    }
                    CommandId::CopySessionId => {
                        let session_id = self
                            .session
                            .read(cx)
                            .model()
                            .session_id()
                            .map(|session_id| session_id.as_str().to_owned());
                        if let Some(session_id) = session_id {
                            cx.write_to_clipboard(ClipboardItem::new_string(session_id));
                        }
                    }
                    CommandId::Compact => {
                        let session_id = self
                            .session
                            .read(cx)
                            .model()
                            .session_id()
                            .cloned()
                            .or_else(|| self.current_session.clone());
                        if let Some(session_id) = session_id {
                            let attempt = self.next_attempt();
                            self.backend.send(BackendCommand::CompactSession {
                                session_id,
                                request: SessionCompactionRequest::default(),
                                attempt,
                            });
                        }
                    }
                    // 这些命令在 `session::commands::is_enabled` 中保持禁用，
                    // 不会产生输出；显式列出以免误以为缺少接线。
                    CommandId::Clear
                    | CommandId::Undo
                    | CommandId::Resend
                    | CommandId::Redo
                    | CommandId::Background
                    | CommandId::Fork
                    | CommandId::Export
                    | CommandId::CopyProjectId
                    | CommandId::FocusInput
                    | CommandId::PreviousMessage
                    | CommandId::NextMessage => {}
                },
                Outgoing::CopyText(text) => {
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                }
                Outgoing::LoadOlder { session_id, cursor } => {
                    if self.current_session.as_ref() == Some(&session_id) {
                        self.backend.send(BackendCommand::SessionMessages {
                            session_id,
                            query: SessionMessagesQuery {
                                limit: Some(session::OLDER_PAGE_LIMIT),
                                cursor: Some(cursor),
                                ..Default::default()
                            },
                        });
                    } else {
                        self.session.update(cx, |screen, _| {
                            screen.fail_messages_page(Some(cursor));
                        });
                    }
                }
            }
        }
    }

    fn open_connect(&mut self, provider_id: String, provider_name: String, cx: &mut Context<Self>) {
        self.close_connect_dialog(cx);
        let dialog = cx.new(|cx| ConnectDialog::new(cx, provider_id, provider_name));
        let subscription = cx.observe(&dialog, |this, dialog, cx| {
            this.on_connect_dialog_changed(&dialog, cx);
        });
        self.connect_dialog = Some(dialog.clone());
        self._connect_dialog_subscription = Some(subscription);
        let effects = dialog.update(cx, |dialog, _| dialog.take_effects());
        cx.notify();
        if !effects.is_empty() {
            self.handle_connect_dialog_effects(&dialog, effects, cx);
        }
    }

    /// 对话框状态变更后取走待处理效果；离开对话框时移除挂载。
    fn on_connect_dialog_changed(
        &mut self,
        dialog: &Entity<ConnectDialog>,
        cx: &mut Context<Self>,
    ) {
        if !self.is_current_connect_dialog(dialog) {
            return;
        }
        let effects = dialog.update(cx, |dialog, _| dialog.take_effects());
        if !effects.is_empty() {
            self.handle_connect_dialog_effects(dialog, effects, cx);
        }
        if matches!(
            dialog.read(cx).state().status(),
            ProviderConnectStatus::Disposed
        ) {
            self.finish_connect_dialog(dialog, cx);
        }
    }

    fn is_current_connect_dialog(&self, dialog: &Entity<ConnectDialog>) -> bool {
        self.connect_dialog
            .as_ref()
            .is_some_and(|current| current.entity_id() == dialog.entity_id())
    }

    fn finish_connect_dialog(&mut self, dialog: &Entity<ConnectDialog>, cx: &mut Context<Self>) {
        if !self.is_current_connect_dialog(dialog) {
            return;
        }
        self.connect_dialog = None;
        self._connect_dialog_subscription = None;
        self.connect_poll = self.connect_poll.wrapping_add(1);
        cx.notify();
    }

    /// 销毁对话框并取消仍在等待的登录尝试。
    fn close_connect_dialog(&mut self, cx: &mut Context<Self>) {
        let Some(dialog) = self.connect_dialog.take() else {
            return;
        };
        self._connect_dialog_subscription = None;
        self.connect_poll = self.connect_poll.wrapping_add(1);
        let effects = dialog.update(cx, |dialog, cx| dialog.dispose(cx));
        if !effects.is_empty() {
            self.handle_connect_dialog_effects(&dialog, effects, cx);
        }
        cx.notify();
    }

    fn dispatch_connect_event(&mut self, event: ProviderConnectEvent, cx: &mut Context<Self>) {
        let Some(dialog) = self.connect_dialog.clone() else {
            return;
        };
        let effects = dialog.update(cx, |dialog, cx| dialog.dispatch(event, cx));
        if !effects.is_empty() {
            self.handle_connect_dialog_effects(&dialog, effects, cx);
        }
        if matches!(
            dialog.read(cx).state().status(),
            ProviderConnectStatus::Disposed
        ) {
            self.finish_connect_dialog(&dialog, cx);
        }
    }

    fn handle_connect_dialog_effects(
        &mut self,
        dialog: &Entity<ConnectDialog>,
        effects: Vec<ProviderConnectEffect>,
        cx: &mut Context<Self>,
    ) {
        let provider_id = dialog.read(cx).provider_id().to_owned();

        for effect in effects {
            match effect {
                ProviderConnectEffect::Load { attempt } => {
                    self.backend.send(BackendCommand::GetIntegration {
                        integration_id: provider_id.clone(),
                        attempt,
                    });
                }
                ProviderConnectEffect::Start {
                    attempt,
                    method,
                    answer,
                } => {
                    self.start_connect(&provider_id, attempt, method, answer);
                }
                ProviderConnectEffect::OpenBrowser { attempt_id, url } => {
                    let opened = open_in_browser(&url);
                    self.dispatch_connect_event(
                        ProviderConnectEvent::BrowserOpened { attempt_id, opened },
                        cx,
                    );
                }
                ProviderConnectEffect::Poll {
                    attempt,
                    sign_in,
                    delay,
                } => {
                    self.schedule_connect_poll(&provider_id, attempt, sign_in, delay, cx);
                }
                ProviderConnectEffect::PollStop => {
                    self.connect_poll = self.connect_poll.wrapping_add(1);
                }
                ProviderConnectEffect::Cancel { target, attempt_id } => {
                    self.cancel_connect_attempt(&provider_id, target, attempt_id);
                }
                ProviderConnectEffect::Submit {
                    attempt,
                    sign_in,
                    value,
                    answer,
                } => {
                    self.submit_connect(&provider_id, attempt, sign_in, value, answer);
                }
                ProviderConnectEffect::Refresh { attempt, .. } => {
                    self.backend.send(BackendCommand::SyncCatalog {
                        attempt: Some(attempt),
                    });
                }
                ProviderConnectEffect::Sync => {
                    self.backend
                        .send(BackendCommand::SyncCatalog { attempt: None });
                }
                ProviderConnectEffect::Complete { .. } => {
                    self.close_connect_dialog(cx);
                }
            }
        }
    }

    fn start_connect(
        &mut self,
        provider_id: &str,
        attempt: u32,
        method: IntegrationMethod,
        answer: Option<FormAnswer>,
    ) {
        let answer = answer.as_ref().map(protocol_form_answer);
        let integration_id = provider_id.to_owned();

        match method.kind {
            MethodKind::OAuth => {
                self.backend.send(BackendCommand::ConnectIntegrationOAuth {
                    integration_id,
                    input: OAuthConnectInput {
                        method_id: method.id.unwrap_or_default(),
                        answer,
                        label: None,
                    },
                    attempt,
                });
            }
            MethodKind::Command => {
                self.backend
                    .send(BackendCommand::ConnectIntegrationCommand {
                        integration_id,
                        input: CommandConnectInput {
                            method_id: method.id.unwrap_or_default(),
                            label: None,
                        },
                        attempt,
                    });
            }
            MethodKind::External => {
                self.backend
                    .send(BackendCommand::ConnectIntegrationExternal {
                        integration_id,
                        input: ExternalConnectInput {
                            method_id: method.id.unwrap_or_default(),
                            answer,
                            label: None,
                        },
                        attempt,
                    });
            }
            MethodKind::Key | MethodKind::Env => {}
        }
    }

    fn submit_connect(
        &mut self,
        provider_id: &str,
        attempt: u32,
        sign_in: ProviderSignIn,
        value: String,
        answer: Option<FormAnswer>,
    ) {
        match sign_in.kind() {
            SignInKind::Key => {
                self.backend.send(BackendCommand::ConnectIntegrationKey {
                    integration_id: provider_id.to_owned(),
                    input: KeyConnectInput {
                        key: value,
                        answer: answer.as_ref().map(protocol_form_answer),
                        label: None,
                    },
                    attempt,
                });
            }
            SignInKind::Code => {
                let Some(attempt_id) = sign_in
                    .authorization()
                    .map(|authorization| authorization.attempt_id.clone())
                else {
                    return;
                };
                self.backend.send(BackendCommand::CompleteOAuthAttempt {
                    integration_id: provider_id.to_owned(),
                    attempt_id,
                    input: OAuthCompleteInput { code: Some(value) },
                    attempt,
                });
            }
            _ => {}
        }
    }

    fn cancel_connect_attempt(
        &mut self,
        provider_id: &str,
        target: CancelTarget,
        attempt_id: String,
    ) {
        match target {
            CancelTarget::Oauth => {
                self.backend.send(BackendCommand::CancelOAuthAttempt {
                    integration_id: provider_id.to_owned(),
                    attempt_id,
                });
            }
            CancelTarget::Command => {
                self.backend.send(BackendCommand::CancelCommandAttempt {
                    integration_id: provider_id.to_owned(),
                    attempt_id,
                });
            }
        }
    }

    fn schedule_connect_poll(
        &mut self,
        provider_id: &str,
        attempt: u32,
        sign_in: ProviderSignIn,
        delay: bool,
        cx: &mut Context<Self>,
    ) {
        self.connect_poll = self.connect_poll.wrapping_add(1);
        if !delay {
            self.send_connect_poll(provider_id, attempt, &sign_in);
            return;
        }
        let token = self.connect_poll;
        let provider_id = provider_id.to_owned();
        let duration = if sign_in.kind() == SignInKind::Command {
            Duration::from_millis(500)
        } else {
            Duration::from_millis(1000)
        };

        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(duration).await;
            let _ = this.update(cx, |app, _| {
                if app.connect_poll == token {
                    app.send_connect_poll(&provider_id, attempt, &sign_in);
                }
            });
        })
        .detach();
    }

    fn send_connect_poll(&mut self, provider_id: &str, attempt: u32, sign_in: &ProviderSignIn) {
        if sign_in.kind() == SignInKind::Command {
            let Some(command) = sign_in.command() else {
                return;
            };
            self.backend.send(BackendCommand::CommandAttemptStatus {
                integration_id: provider_id.to_owned(),
                attempt_id: command.attempt_id.clone(),
                attempt,
            });
            return;
        }
        let Some(authorization) = sign_in.authorization() else {
            return;
        };
        self.backend.send(BackendCommand::OAuthAttemptStatus {
            integration_id: provider_id.to_owned(),
            attempt_id: authorization.attempt_id.clone(),
            attempt,
        });
    }

    fn handle_connect_effects(
        &mut self,
        effects: Vec<ServerConnectEffect>,
        cx: &mut Context<Self>,
    ) {
        for effect in effects {
            match effect {
                ServerConnectEffect::ConnectLink {
                    attempt,
                    fallback_url,
                    ..
                } => {
                    self.error = Some("服务器连接命令尚未接入后端".to_owned());
                    self.connect.update(cx, |screen, cx| {
                        let _ = screen.dispatch(
                            ServerConnectEvent::SubmitFailed {
                                attempt,
                                error: ServerConnectError::ConnectionFailed { url: fallback_url },
                            },
                            cx,
                        );
                    });
                }
                ServerConnectEffect::ConnectHttp { attempt, http } => {
                    self.error = Some("服务器连接命令尚未接入后端".to_owned());
                    self.connect.update(cx, |screen, cx| {
                        let _ = screen.dispatch(
                            ServerConnectEvent::SubmitFailed {
                                attempt,
                                error: ServerConnectError::ConnectionFailed { url: http.url },
                            },
                            cx,
                        );
                    });
                }
                ServerConnectEffect::Save { .. } => {
                    self.error = Some("服务器保存命令尚未接入后端".to_owned());
                    self.connect.update(cx, |screen, cx| screen.fail_save(cx));
                }
                ServerConnectEffect::TimerStart { .. }
                | ServerConnectEffect::TimerStop
                | ServerConnectEffect::Close { .. } => {}
            }
        }
        cx.notify();
    }

    /// 打开设置弹窗；`Route::Settings` 作为弹窗打开状态，关闭后恢复到 `last_route`。
    pub(crate) fn open_settings(&mut self, cx: &mut Context<Self>) {
        self.navigation.update(cx, |navigation, cx| {
            navigation.navigate(Route::Settings { page: None }, cx);
        });
    }

    fn close_settings(&mut self, cx: &mut Context<Self>) {
        self.close_connect_dialog(cx);
        let route = self.last_route.clone();
        self.navigation
            .update(cx, |navigation, cx| navigation.navigate(route, cx));
    }

    pub(crate) fn toggle_terminal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.layout.toggle_terminal() {
            let cwd = terminal_working_directory();
            self.terminal.update(cx, |screen, cx| {
                screen.ensure_started(cwd, window, cx);
                screen.focus(window, cx);
            });
        } else {
            self.composer
                .update(cx, |composer, cx| composer.focus(window, cx));
        }
        cx.notify();
    }

    /// 切换左侧导航栏开合；标题栏按钮与 `sidebar.toggle` 命令共用。
    pub(crate) fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        self.layout.toggle_sidebar();
        cx.notify();
    }

    /// 切换右侧侧面板开合；标题栏 review 按钮、面板按钮与 `review.toggle` 命令共用。
    pub(crate) fn toggle_side_panel(&mut self, cx: &mut Context<Self>) {
        let opened = self.layout.toggle_panel();
        if opened {
            self.side_panel
                .update(cx, |panel, cx| panel.ensure_new_tab(cx));
        }
        cx.notify();
    }

    /// 收起右侧侧面板；面板内关闭最后一个标签页时由面板实体请求。
    pub(crate) fn close_side_panel(&mut self, cx: &mut Context<Self>) {
        self.layout.set_panel_opened(false);
        cx.notify();
    }

    /// 处理左右面板的宽度拖动事件。
    fn handle_resize(&mut self, target: ResizeTarget, event: ResizeEvent, cx: &mut Context<Self>) {
        match event {
            ResizeEvent::Start(x) => {
                self.layout.begin_resize(target, x);
                cx.notify();
            }
            ResizeEvent::Move(x) => {
                if !self.resizing(target) {
                    return;
                }
                if self.layout.update_resize(x) {
                    self.sync_panel_widths(cx);
                    cx.notify();
                }
            }
            ResizeEvent::End => {
                if self.resizing(target) && self.layout.end_resize() {
                    cx.notify();
                }
            }
        }
    }

    /// 当前拖动是否正是 `target` 这个手柄发起的。
    fn resizing(&self, target: ResizeTarget) -> bool {
        self.layout.resize_target() == Some(target)
    }

    /// 把布局中的面板宽度同步到侧栏与右侧面板实体。
    fn sync_panel_widths(&mut self, cx: &mut Context<Self>) {
        let sidebar_width = px(self.layout.sidebar.width);
        self.sidebar
            .update(cx, |sidebar, cx| sidebar.set_width(sidebar_width, cx));
    }

    pub(crate) fn new_terminal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.layout.terminal.opened = true;
        let cwd = terminal_working_directory();
        self.terminal.update(cx, |screen, cx| {
            screen.restart(cwd, window, cx);
            screen.focus(window, cx);
        });
        cx.notify();
    }

    pub(crate) fn clear_terminal(&mut self, cx: &mut Context<Self>) {
        self.terminal.update(cx, |screen, cx| screen.clear(cx));
        cx.notify();
    }
}

/// 注册窗口级动作监听；只应在应用启动时调用一次。
pub fn install_actions(cx: &mut App) {
    App::on_action(cx, handle_quote);
}

fn handle_quote(action: &composer::QuoteSelection, cx: &mut App) {
    let Some(handle) = cx.active_window() else {
        return;
    };
    let Some(handle) = handle.downcast::<VulkarsApp>() else {
        return;
    };
    let text = action.text.to_string();
    cx.defer(move |cx| {
        let _ = handle.update(cx, |app, window, cx| {
            app.composer.update(cx, |composer, cx| {
                composer.add_quote(text, None, cx);
                composer.focus(window, cx);
            });
            cx.notify();
        });
    });
}

fn catalog_plugin_from_entry(entry: PluginLocalEntry) -> explore::catalog::CatalogPlugin {
    let display = entry
        .display
        .unwrap_or_else(|| protocol::plugin::PluginDisplay {
            name: entry.id.clone(),
            description: String::new(),
            author: None,
            repository: None,
            category: None,
            icon: None,
            skills: None,
            tools: None,
        });
    let version = entry
        .versions
        .first()
        .map(|version| version.version.clone());
    explore::catalog::CatalogPlugin {
        id: entry.id.clone(),
        name: display.name,
        category: display.category,
        author: display.author.unwrap_or_default(),
        description: display.description,
        icon: display.icon,
        details: entry.details,
        package: entry.id,
        repository: display.repository.unwrap_or_default(),
        integrated: false,
        bundle: None,
        version,
        versions: entry.versions,
        tools: display.tools.unwrap_or_default(),
        mcp_servers: Vec::new(),
        skills: display.skills.unwrap_or_default(),
        runtime: entry.runtime,
    }
}

fn terminal_working_directory() -> PathBuf {
    std::env::current_dir()
        .ok()
        .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("/"))
}

fn working_project() -> (String, String) {
    let path = terminal_working_directory();
    let directory = path.to_string_lossy().into_owned();
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| directory.clone());
    (name, directory)
}

impl Render for VulkarsApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme(window.appearance());
        window.set_rem_size(px(theme.typography.ui_size));
        let title = session::header::session_title(self.session.read(cx).model());
        let main_view = self.session.read(cx).main_view().clone();
        let weak_main_view = cx.weak_entity();
        let on_main_view = move |view: MainView, _window: &mut Window, cx: &mut App| {
            let _ = weak_main_view.update(cx, |app, cx| {
                app.session
                    .update(cx, |screen, cx| screen.set_main_view(view, cx));
                cx.notify();
            });
        };
        let route = self.navigation.read(cx).route().clone();
        let settings_open = matches!(route, Route::Settings { .. });
        let effective_route = if settings_open {
            &self.last_route
        } else {
            &route
        };

        let (main, footer): (AnyElement, Option<AnyElement>) = {
            let composer = Some(self.composer.clone().into_any_element());
            match effective_route {
                // 新建会话页的输入区位于页面垂直中心，由屏幕内部容纳。
                Route::NewSession { .. } => (self.new_session.clone().into_any_element(), None),
                // 设置是覆盖层；`last_route` 异常缺失时按新会话页兜底。
                Route::Settings { .. } => (self.new_session.clone().into_any_element(), None),
                Route::Session { .. } => {
                    let session = self.session.clone();
                    let main = if cfg!(target_os = "windows") {
                        let on_review = cx.listener(|app, _: &ClickEvent, _, cx| {
                            app.toggle_side_panel(cx);
                        });
                        let head = crate::session::view::panel_head::render(
                            &theme,
                            &crate::session::view::panel_head::PanelHeadView {
                                title: &title,
                                workspace: None,
                                branch: None,
                                review_open: self.layout.side_panel_visible_on(effective_route),
                                main_view: &main_view,
                            },
                            on_review,
                            on_main_view.clone(),
                        );
                        crate::shell::page::panel()
                            .child(head)
                            .child(div().flex_1().min_h(px(0.)).w_full().child(session))
                            .into_any_element()
                    } else {
                        session.into_any_element()
                    };
                    (main, composer)
                }
                Route::Inbox => (self.inbox.clone().into_any_element(), None),
                Route::Scheduled => (self.scheduled.clone().into_any_element(), None),
                Route::Explore { .. } => (self.explore.clone().into_any_element(), None),
                Route::Knowledge => (self.knowledge.clone().into_any_element(), None),
                Route::Connect { .. } => (self.connect.clone().into_any_element(), None),
                Route::Plugin { .. } => (self.plugin.clone().into_any_element(), None),
                Route::Components => (
                    crate::shell::page::panel()
                        .items_center()
                        .justify_center()
                        .child(ui::widgets::empty_state(
                            &theme,
                            "组件",
                            "组件浏览页尚未接入。",
                        ))
                        .into_any_element(),
                    None,
                ),
            }
        };
        let overlay = if settings_open || self.connect_dialog.is_some() {
            let mut layer = div().absolute().inset_0();
            if settings_open {
                layer = layer.child(self.settings.clone());
            }
            if let Some(dialog) = self.connect_dialog.as_ref() {
                layer = layer.child(div().absolute().inset_0().child(dialog.clone()));
            }
            Some(layer.into_any_element())
        } else {
            None
        };

        let banner = match &self.connection {
            Connection::Connected => self
                .error
                .as_ref()
                .map(|error| (format!("操作失败：{error}"), true)),
            Connection::Connecting => Some(("正在连接后端服务…".to_owned(), false)),
            Connection::Disconnected(error) => {
                Some((format!("后端服务未连接（{error}），正在重试…"), true))
            }
        };
        let banner = banner.as_ref().map(|(text, accent)| ShellBanner {
            text,
            accent: *accent,
        });
        let terminal = self
            .layout
            .terminal
            .opened
            .then(|| self.terminal.clone().into_any_element());
        // 设置弹窗叠在底层路由之上，开合弹窗不改变左右侧栏的可见状态。
        let sidebar_visible = self.layout.sidebar_visible_on(effective_route);
        let side_panel_visible = self.layout.side_panel_visible_on(effective_route);
        let dragging = self.layout.resize_target();
        let weak = cx.weak_entity();
        let on_sidebar_resize = {
            let weak = weak.clone();
            move |event: ResizeEvent, _window: &mut Window, cx: &mut App| {
                let _ = weak.update(cx, |app, cx| {
                    app.handle_resize(ResizeTarget::Sidebar, event, cx);
                });
            }
        };
        let on_side_panel_resize = move |event: ResizeEvent, _window: &mut Window, cx: &mut App| {
            let _ = weak.update(cx, |app, cx| {
                app.handle_resize(ResizeTarget::SidePanel, event, cx);
            });
        };
        let handles_enabled = self.connect_dialog.is_none() && !settings_open;
        let sidebar_width = self.layout.sidebar.width;
        let sidebar_dragging = dragging == Some(ResizeTarget::Sidebar);
        let sidebar_target = if sidebar_visible { sidebar_width } else { 0. };
        let (sidebar_animated, sidebar_moving) = self.sidebar_motion.step(
            sidebar_target,
            sidebar_dragging || cx.reduce_motion(),
            Instant::now(),
        );
        if sidebar_moving {
            window.request_animation_frame();
        }
        let sidebar_animated = sidebar_animated.max(0.);
        let sidebar = crate::shell::view::resize::panel(
            &theme,
            PanelResize {
                id: "sidebar-resize",
                width: px(sidebar_animated),
                edge: ResizeEdge::End,
                dragging: sidebar_dragging,
                enabled: sidebar_visible && handles_enabled,
                anchor_end: false,
            },
            on_sidebar_resize,
            self.sidebar.clone(),
        )
        // Electron 只在 macOS 的侧栏右缘画发丝分割线，Windows 保持无分割的表面；
        // 完全收起后不再保留边框，避免主区域左缘多出一条竖线。
        .when(cfg!(target_os = "macos") && sidebar_animated > 0.5, |el| {
            el.border_r_1().border_color(theme.colors.hairline)
        })
        .into_any_element();
        let side_panel_dragging = dragging == Some(ResizeTarget::SidePanel);
        let side_panel_target = if side_panel_visible {
            self.layout.side_panel_width
        } else {
            0.
        };
        let (side_panel_animated, side_panel_moving) = self.side_panel_motion.step(
            side_panel_target,
            side_panel_dragging || cx.reduce_motion(),
            Instant::now(),
        );
        if side_panel_moving {
            window.request_animation_frame();
        }
        let side_panel_animated = side_panel_animated.max(0.);
        let side_panel = (side_panel_animated > 0.5).then(|| {
            let content = div()
                .w(px(self.layout.side_panel_width))
                .h_full()
                .flex_shrink_0()
                .child(self.side_panel.clone());
            crate::shell::view::resize::panel(
                &theme,
                PanelResize {
                    id: "side-panel-resize",
                    width: px(side_panel_animated),
                    edge: ResizeEdge::Start,
                    dragging: side_panel_dragging,
                    enabled: side_panel_visible && handles_enabled,
                    anchor_end: true,
                },
                on_side_panel_resize,
                content,
            )
            .border_l_1()
            .border_color(theme.colors.border_strong)
            .into_any_element()
        });
        let view = ShellView {
            terminal_height: px(self.layout.terminal.height),
            banner,
            side_panel_width: px(side_panel_animated),
            maximized: window.is_maximized(),
        };
        let empty = matches!(effective_route, Route::NewSession { .. });
        let session = matches!(effective_route, Route::Session { .. });
        let on_toggle_sidebar = cx.listener(|app, _: &ClickEvent, _, cx| app.toggle_sidebar(cx));
        let on_review = cx.listener(|app, _: &ClickEvent, _, cx| app.toggle_side_panel(cx));
        let titlebar_view = SessionTitlebarView {
            sidebar_width: px(sidebar_animated),
            side_panel_width: px(side_panel_animated),
            side_panel_open: side_panel_visible,
            sidebar_open: sidebar_visible,
            title: &title,
            workspace: None,
            branch: None,
            maximized: window.is_maximized(),
            empty,
            session,
            main_view: &main_view,
        };
        crate::shell::view::root::render(
            &theme,
            &view,
            render_titlebar(
                &theme,
                &titlebar_view,
                Some(self.menu_bar.clone().into_any_element()),
                on_toggle_sidebar,
                on_review,
                on_main_view,
            ),
            Some(sidebar),
            main,
            side_panel,
            footer,
            overlay,
            terminal,
        )
    }
}

/// 打开一个应用窗口；启动流程与菜单里的“新建窗口”共用。
pub fn open_window(cx: &mut App) {
    let bounds = Bounds::centered(None, size(px(1280.), px(800.)), cx);
    cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(960.), px(600.))),
            titlebar: Some(TitlebarOptions {
                title: Some("vulkars".into()),
                appears_transparent: true,
                traffic_light_position: Some(point(px(14.), px(15.))),
            }),
            app_owns_titlebar_drag: true,
            ..Default::default()
        },
        |window, cx| {
            let app = cx.new(VulkarsApp::new);
            let theme = Theme::from_appearance(window.appearance());
            // GPUI 默认 1rem 为 16px；让 rem 单位也跟随主题默认字号。
            window.set_rem_size(px(theme.typography.ui_size));
            #[cfg(target_os = "windows")]
            clear_always_on_top(window);
            let weak = app.downgrade();
            window
                .observe_window_appearance(move |_, cx| {
                    let _ = weak.update(cx, |_, cx| cx.notify());
                })
                .detach();
            app
        },
    )
    .detach_and_log_err(cx);
}

/// Windows 下清掉窗口残留的置顶样式，让它能正常被其它窗口覆盖。
#[cfg(target_os = "windows")]
fn clear_always_on_top(window: &Window) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        GWL_EXSTYLE, GetWindowLongPtrW, HWND_NOTOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
        SetWindowLongPtrW, SetWindowPos, WS_EX_TOPMOST,
    };

    let Ok(handle) = <Window as HasWindowHandle>::window_handle(window) else {
        return;
    };
    let RawWindowHandle::Win32(handle) = handle.as_raw() else {
        return;
    };
    let hwnd = HWND(handle.hwnd.get() as *mut core::ffi::c_void);
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style & !(WS_EX_TOPMOST.0 as isize));
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_NOTOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }
}
