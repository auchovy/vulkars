// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 左侧导航栏（对应 `packages/app/src/shell/replica/sidebar.tsx` 与
//! `primary-nav.tsx`）。
//!
//! 视觉组件位于 [`crate::shell::view::sidebar`]，这里保留实体状态、数据投影与动作接线。
//! 同时保留无参的 [`render`] 供静态演示调用。[`Sidebar`] 实体观察
//! [`Navigation`] 并在点击后通过 `Navigation::navigate` 切换路由。

use std::collections::HashSet;

use client::Client;
use gpui::{
    AnyElement, ClickEvent, Context, Entity, FocusHandle, KeyDownEvent, Pixels, Render,
    ScrollHandle, Window, prelude::*,
};
use protocol::id::SessionId;
use protocol::session::{SessionInfo, SessionUpdateRequest};
use theme::Theme;
use tokio::sync::mpsc;
use ui::icons::Icon;

use crate::module;
use crate::navigation::{Navigation, Route};
use crate::runtime::backend;
use crate::shell::view::sidebar::{
    RailDestination, SidebarAction, SidebarManagerEntry, SidebarManagerView, SidebarProjectData,
    SidebarSessionData, SidebarView,
};

/// 一级导航目的地，对应 `primary-nav.tsx` 的 `DESTINATIONS`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidebarDestination {
    NewSession,
    Inbox,
    Scheduled,
    Explore,
    Knowledge,
    Settings,
}

impl SidebarDestination {
    pub const PRIMARY: [Self; 5] = [
        Self::NewSession,
        Self::Inbox,
        Self::Scheduled,
        Self::Explore,
        Self::Knowledge,
    ];

    /// 侧栏顶部实际展示的四个目的地，顺序与 Electron 一致。
    pub const RAIL: [Self; 4] = [Self::Inbox, Self::Scheduled, Self::Knowledge, Self::Explore];

    pub fn label(self) -> &'static str {
        match self {
            Self::NewSession => "新会话",
            Self::Inbox => RailDestination::Inbox.label(),
            Self::Scheduled => RailDestination::Scheduled.label(),
            Self::Explore => RailDestination::Explore.label(),
            Self::Knowledge => RailDestination::Knowledge.label(),
            Self::Settings => "设置",
        }
    }

    pub fn icon(self) -> Option<Icon> {
        self.rail().map(RailDestination::icon)
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::NewSession => "new-session",
            Self::Inbox => "inbox",
            Self::Scheduled => "scheduled",
            Self::Explore => "explore",
            Self::Knowledge => "knowledge",
            Self::Settings => "settings",
        }
    }

    pub fn route(self) -> Route {
        match self {
            Self::NewSession => Route::NewSession { draft_id: None },
            Self::Inbox => Route::Inbox,
            Self::Scheduled => Route::Scheduled,
            Self::Explore => Route::Explore {
                section: None,
                id: None,
            },
            Self::Knowledge => Route::Knowledge,
            Self::Settings => Route::Settings { page: None },
        }
    }

    /// 当前路由是否属于该导航项；探索子路由与设置子页也算对应项。
    pub fn is_active(self, route: &Route) -> bool {
        match self {
            Self::NewSession => matches!(route, Route::NewSession { .. }),
            Self::Inbox => matches!(route, Route::Inbox),
            Self::Scheduled => matches!(route, Route::Scheduled),
            Self::Explore => matches!(route, Route::Explore { .. }),
            Self::Knowledge => matches!(route, Route::Knowledge),
            Self::Settings => matches!(route, Route::Settings { .. }),
        }
    }

    /// rail 四项对应的 ui 语义目的地；其余目的地返回 None。
    fn rail(self) -> Option<RailDestination> {
        match self {
            Self::Inbox => Some(RailDestination::Inbox),
            Self::Scheduled => Some(RailDestination::Scheduled),
            Self::Knowledge => Some(RailDestination::Knowledge),
            Self::Explore => Some(RailDestination::Explore),
            Self::NewSession | Self::Settings => None,
        }
    }
}

impl From<RailDestination> for SidebarDestination {
    fn from(destination: RailDestination) -> Self {
        match destination {
            RailDestination::Inbox => Self::Inbox,
            RailDestination::Scheduled => Self::Scheduled,
            RailDestination::Knowledge => Self::Knowledge,
            RailDestination::Explore => Self::Explore,
        }
    }
}

/// 侧栏会话行。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SidebarSession {
    pub server: String,
    pub id: String,
    pub title: String,
    pub unread: bool,
}

impl SidebarSession {
    pub fn new(server: impl Into<String>, id: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            server: server.into(),
            id: id.into(),
            title: title.into(),
            unread: false,
        }
    }

    pub fn unread(mut self, unread: bool) -> Self {
        self.unread = unread;
        self
    }

    pub fn route(&self) -> Route {
        Route::Session {
            server: self.server.clone(),
            session_id: self.id.clone(),
        }
    }
}

impl SidebarSessionData for SidebarSession {
    fn title(&self) -> &str {
        &self.title
    }

    fn unread(&self) -> bool {
        self.unread
    }
}

/// 项目分组。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SidebarProject {
    pub id: String,
    pub name: String,
    pub expanded: bool,
    pub sessions: Vec<SidebarSession>,
}

impl SidebarProject {
    pub fn new(id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            expanded: true,
            sessions: Vec::new(),
        }
    }

    pub fn with_sessions(mut self, sessions: Vec<SidebarSession>) -> Self {
        self.sessions = sessions;
        self
    }
}

impl SidebarProjectData for SidebarProject {
    type Session = SidebarSession;

    fn name(&self) -> &str {
        &self.name
    }

    fn expanded(&self) -> bool {
        self.expanded
    }

    fn sessions(&self) -> &[SidebarSession] {
        &self.sessions
    }
}

/// 侧栏数据模型；项目、会话、账户均由驱动层注入。
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct SidebarModel {
    pub account_name: Option<String>,
    pub reconnecting: bool,
    pub projects: Vec<SidebarProject>,
}

/// 会话管理面板里的一条可勾选会话。
#[derive(Clone, Debug, PartialEq, Eq)]
struct ManagerEntry {
    id: String,
    title: String,
    archived: bool,
    selected: bool,
}

/// 会话管理面板的加载状态与列表。
#[derive(Clone, Debug, Default)]
struct ManagerState {
    entries: Vec<ManagerEntry>,
    loading: bool,
    error: Option<String>,
}

/// 观察导航状态的侧栏实体。
pub struct Sidebar {
    navigation: Entity<Navigation>,
    model: SidebarModel,
    width: Pixels,
    scroll: ScrollHandle,
    search_open: bool,
    query: String,
    search_focus: FocusHandle,
    manager: Option<ManagerState>,
    manager_generation: u64,
    archived: HashSet<String>,
    archived_generation: u64,
}

impl Sidebar {
    pub fn new(navigation: Entity<Navigation>, width: Pixels, cx: &mut Context<Self>) -> Self {
        Self::with_model(navigation, width, SidebarModel::default(), cx)
    }

    pub fn with_model(
        navigation: Entity<Navigation>,
        width: Pixels,
        model: SidebarModel,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&navigation, |_, _, cx| cx.notify()).detach();
        Self {
            navigation,
            model,
            width,
            scroll: ScrollHandle::default(),
            search_open: false,
            query: String::new(),
            search_focus: cx.focus_handle(),
            manager: None,
            manager_generation: 0,
            archived: HashSet::new(),
            archived_generation: 0,
        }
    }

    pub fn model(&self) -> &SidebarModel {
        &self.model
    }

    pub fn set_width(&mut self, width: Pixels, cx: &mut Context<Self>) {
        if self.width == width {
            return;
        }
        self.width = width;
        cx.notify();
    }

    pub fn set_model(&mut self, model: SidebarModel, cx: &mut Context<Self>) {
        if self.model == model {
            return;
        }
        self.model = model;
        self.refresh_archived(cx);
        cx.notify();
    }

    /// 工作区列表在模型基础上过滤掉已归档会话；搜索过滤在视图层按
    /// `query` 再做一次，因此这里只处理归档状态。
    fn visible_projects(&self) -> Vec<SidebarProject> {
        if self.archived.is_empty() {
            return self.model.projects.clone();
        }
        self.model
            .projects
            .iter()
            .filter_map(|project| {
                let sessions: Vec<SidebarSession> = project
                    .sessions
                    .iter()
                    .filter(|session| !self.archived.contains(&session.id))
                    .cloned()
                    .collect();
                if sessions.is_empty() {
                    return None;
                }
                Some(SidebarProject {
                    id: project.id.clone(),
                    name: project.name.clone(),
                    expanded: project.expanded,
                    sessions,
                })
            })
            .collect()
    }

    fn apply_action(&mut self, action: SidebarAction, window: &mut Window, cx: &mut Context<Self>) {
        match action {
            SidebarAction::NewSession => {
                self.navigate(Route::NewSession { draft_id: None }, cx);
            }
            SidebarAction::Navigate(destination) => {
                let destination = SidebarDestination::from(destination);
                self.navigate(destination.route(), cx);
            }
            SidebarAction::Search => {
                if self.search_open {
                    self.search_open = false;
                    self.query.clear();
                } else {
                    self.search_open = true;
                    self.query.clear();
                    self.manager = None;
                    window.focus(&self.search_focus, cx);
                }
                cx.notify();
            }
            SidebarAction::Archive => {
                if self.manager.is_some() {
                    self.manager = None;
                    self.manager_generation = self.manager_generation.wrapping_add(1);
                } else {
                    self.search_open = false;
                    self.query.clear();
                    self.open_manager(cx);
                }
                cx.notify();
            }
            SidebarAction::Locate => {
                let route = self.navigation.read(cx).route().clone();
                let projects = self.visible_projects();
                let Some((project, _)) = Sidebar::selection(&projects, &route) else {
                    return;
                };
                let Some(original) = self
                    .model
                    .projects
                    .iter()
                    .position(|item| item.id == projects[project].id)
                else {
                    return;
                };
                if let Some(item) = self.model.projects.get_mut(original) {
                    item.expanded = true;
                }
                self.query.clear();
                self.search_open = false;
                self.manager = None;
                let projects = self.visible_projects();
                let Some((project, session)) = Sidebar::selection(&projects, &route) else {
                    return;
                };
                let row = Sidebar::workspace_row(&projects, project, session);
                self.scroll.scroll_to_item(row);
                cx.notify();
            }
            SidebarAction::ToggleProject(index) => {
                let projects = self.visible_projects();
                let Some(target) = projects.get(index) else {
                    return;
                };
                let Some(original) = self
                    .model
                    .projects
                    .iter()
                    .position(|item| item.id == target.id)
                else {
                    return;
                };
                if let Some(project) = self.model.projects.get_mut(original) {
                    project.expanded = !project.expanded;
                    cx.notify();
                }
            }
            SidebarAction::OpenSession { project, session } => {
                let projects = self.visible_projects();
                let Some(route) = projects
                    .get(project)
                    .and_then(|item| item.sessions.get(session))
                    .map(SidebarSession::route)
                else {
                    return;
                };
                self.navigate(route, cx);
            }
            SidebarAction::Settings => {
                self.navigate(Route::Settings { page: None }, cx);
            }
            SidebarAction::ManagerClose => {
                self.manager = None;
                self.manager_generation = self.manager_generation.wrapping_add(1);
                cx.notify();
            }
            SidebarAction::ManagerRefresh => self.load_manager(cx),
            SidebarAction::ManagerToggle(index) => {
                if let Some(entry) = self
                    .manager
                    .as_mut()
                    .and_then(|manager| manager.entries.get_mut(index))
                {
                    entry.selected = !entry.selected;
                    cx.notify();
                }
            }
            SidebarAction::ManagerArchive => self.archive_selected(true, cx),
            SidebarAction::ManagerUnarchive => self.archive_selected(false, cx),
        }
    }

    fn navigate(&self, route: Route, cx: &mut Context<Self>) {
        self.navigation.update(cx, |navigation, cx| {
            navigation.navigate(route, cx);
        });
    }

    fn open_manager(&mut self, cx: &mut Context<Self>) {
        self.manager = Some(ManagerState {
            loading: true,
            ..Default::default()
        });
        self.load_manager(cx);
    }

    fn load_manager(&mut self, cx: &mut Context<Self>) {
        let Some(manager) = self.manager.as_mut() else {
            return;
        };
        manager.loading = true;
        manager.error = None;
        self.manager_generation = self.manager_generation.wrapping_add(1);
        let generation = self.manager_generation;
        let mut receiver = request_sessions();
        cx.spawn(async move |this, cx| {
            if let Some(result) = receiver.recv().await {
                let _ = this.update(cx, |sidebar, cx| {
                    sidebar.finish_manager_load(generation, result, cx);
                });
            }
        })
        .detach();
        cx.notify();
    }

    fn finish_manager_load(
        &mut self,
        generation: u64,
        result: Result<Vec<SessionInfo>, String>,
        cx: &mut Context<Self>,
    ) {
        if generation != self.manager_generation {
            return;
        }
        let Some(manager) = self.manager.as_mut() else {
            return;
        };
        manager.loading = false;
        match result {
            Ok(sessions) => {
                let selected: HashSet<String> = manager
                    .entries
                    .iter()
                    .filter(|entry| entry.selected)
                    .map(|entry| entry.id.clone())
                    .collect();
                manager.entries = sessions
                    .into_iter()
                    .map(|session| {
                        let id = session.id.as_str().to_owned();
                        let selected = selected.contains(&id);
                        ManagerEntry {
                            archived: session.archived,
                            selected,
                            title: session.title.unwrap_or_else(|| "新会话".to_owned()),
                            id,
                        }
                    })
                    .collect();
                manager.error = None;
                self.archived = manager
                    .entries
                    .iter()
                    .filter(|entry| entry.archived)
                    .map(|entry| entry.id.clone())
                    .collect();
                self.archived_generation = self.archived_generation.wrapping_add(1);
            }
            Err(error) => {
                manager.error = Some(format!("加载会话失败：{error}"));
            }
        }
        cx.notify();
    }

    fn archive_selected(&mut self, archived: bool, cx: &mut Context<Self>) {
        let Some(manager) = self.manager.as_mut() else {
            return;
        };
        let ids: Vec<String> = manager
            .entries
            .iter()
            .filter(|entry| entry.selected && entry.archived != archived)
            .map(|entry| entry.id.clone())
            .collect();
        if ids.is_empty() {
            return;
        }
        manager.loading = true;
        manager.error = None;
        self.manager_generation = self.manager_generation.wrapping_add(1);
        let generation = self.manager_generation;
        let task_ids = ids.clone();
        let url = backend::server_url();
        let (tx, mut rx) = mpsc::unbounded_channel::<Result<(), String>>();
        backend::spawn_task(async move {
            let client = Client::new(url);
            let update = SessionUpdateRequest {
                archived: Some(archived),
                ..Default::default()
            };
            let mut failure = None;
            for id in task_ids {
                let session_id = SessionId::new(id);
                if let Err(error) = client.update_session(&session_id, &update).await {
                    failure = Some(error.to_string());
                    break;
                }
            }
            let result = match failure {
                Some(error) => Err(error),
                None => Ok(()),
            };
            let _ = tx.send(result);
        });
        cx.spawn(async move |this, cx| {
            if let Some(result) = rx.recv().await {
                let _ = this.update(cx, |sidebar, cx| {
                    sidebar.finish_archive(generation, archived, ids, result, cx);
                });
            }
        })
        .detach();
        cx.notify();
    }

    fn finish_archive(
        &mut self,
        generation: u64,
        archived: bool,
        ids: Vec<String>,
        result: Result<(), String>,
        cx: &mut Context<Self>,
    ) {
        if generation != self.manager_generation {
            return;
        }
        let Some(manager) = self.manager.as_mut() else {
            return;
        };
        manager.loading = false;
        match result {
            Ok(()) => {
                let ids: HashSet<String> = ids.into_iter().collect();
                manager.error = None;
                for entry in manager.entries.iter_mut() {
                    if ids.contains(&entry.id) {
                        entry.archived = archived;
                        entry.selected = false;
                    }
                }
                for id in &ids {
                    if archived {
                        self.archived.insert(id.clone());
                    } else {
                        self.archived.remove(id);
                    }
                }
                self.archived_generation = self.archived_generation.wrapping_add(1);
            }
            Err(error) => {
                let label = if archived {
                    "归档失败"
                } else {
                    "恢复失败"
                };
                manager.error = Some(format!("{label}：{error}"));
            }
        }
        cx.notify();
    }

    /// 后台同步已归档会话集合，供工作区列表过滤；失败时保持原状。
    fn refresh_archived(&mut self, cx: &mut Context<Self>) {
        self.archived_generation = self.archived_generation.wrapping_add(1);
        let generation = self.archived_generation;
        let mut receiver = request_sessions();
        cx.spawn(async move |this, cx| {
            if let Some(Ok(sessions)) = receiver.recv().await {
                let _ = this.update(cx, |sidebar, cx| {
                    if generation != sidebar.archived_generation {
                        return;
                    }
                    sidebar.archived = sessions
                        .iter()
                        .filter(|session| session.archived)
                        .map(|session| session.id.as_str().to_owned())
                        .collect();
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn on_search_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        if event.keystroke.key.eq_ignore_ascii_case("escape") {
            if self.query.is_empty() {
                self.search_open = false;
            } else {
                self.query.clear();
            }
            cx.notify();
            return;
        }
        if module::edit_query(&mut self.query, event) {
            cx.notify();
        }
    }

    fn active_rail(route: &Route) -> Option<RailDestination> {
        SidebarDestination::RAIL
            .into_iter()
            .find(|destination| destination.is_active(route))
            .and_then(SidebarDestination::rail)
    }

    /// 选中会话所在行在滚动区直接子项中的下标：工作区标题占第 0 行，
    /// 之后每个项目一行，展开的项目再依次排入各自的会话行。
    fn workspace_row(projects: &[SidebarProject], project: usize, session: usize) -> usize {
        let mut row = 1;
        for (index, item) in projects.iter().enumerate() {
            row += 1;
            if index == project {
                return row + session;
            }
            if item.expanded {
                row += item.sessions.len();
            }
        }
        row
    }

    fn selection(projects: &[SidebarProject], route: &Route) -> Option<(usize, usize)> {
        let Route::Session { server, session_id } = route else {
            return None;
        };
        projects
            .iter()
            .enumerate()
            .find_map(|(project_index, project)| {
                project
                    .sessions
                    .iter()
                    .position(|session| &session.server == server && &session.id == session_id)
                    .map(|session_index| (project_index, session_index))
            })
    }
}

/// 在共享后端运行时请求会话列表，通过通道把结果送回界面。
fn request_sessions() -> mpsc::UnboundedReceiver<Result<Vec<SessionInfo>, String>> {
    let (tx, rx) = mpsc::unbounded_channel();
    let url = backend::server_url();
    backend::spawn_task(async move {
        let client = Client::new(url);
        let result = client
            .list_sessions()
            .await
            .map_err(|error| error.to_string());
        let _ = tx.send(result);
    });
    rx
}

impl Render for Sidebar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::from_appearance(window.appearance());
        let projects = self.visible_projects();
        let (active_rail, active_project, selected_session) = {
            let route = self.navigation.read(cx).route();
            let selected = Sidebar::selection(&projects, route);
            (
                Sidebar::active_rail(route),
                selected.map(|(project, _)| project),
                selected,
            )
        };
        let search_input = self.search_open.then(|| {
            let width = (self.width.as_f32() - 16.).max(120.);
            let on_key = cx.listener(|this, event: &KeyDownEvent, _, cx| {
                this.on_search_key(event, cx);
            });
            let on_click = cx.listener(|this, _: &ClickEvent, window, cx| {
                window.focus(&this.search_focus, cx);
            });
            module::search_field(
                &theme,
                "sidebar-search",
                &self.query,
                "搜索会话",
                width,
                &self.search_focus,
                on_key,
                on_click,
            )
            .into_any_element()
        });
        let manager_entries: Vec<SidebarManagerEntry<'_>> = self
            .manager
            .as_ref()
            .map(|state| {
                state
                    .entries
                    .iter()
                    .map(|entry| SidebarManagerEntry {
                        title: entry.title.as_str(),
                        archived: entry.archived,
                        selected: entry.selected,
                    })
                    .collect()
            })
            .unwrap_or_default();
        let manager = self.manager.as_ref().map(|state| SidebarManagerView {
            entries: &manager_entries,
            loading: state.loading,
            error: state.error.as_deref(),
        });
        let view = SidebarView {
            width: self.width,
            active_rail,
            active_project,
            selected_session,
            projects: &projects,
            scroll: &self.scroll,
            query: &self.query,
            manager,
            account_name: self.model.account_name.as_deref(),
            reconnecting: self.model.reconnecting,
        };
        let this = cx.weak_entity();
        crate::shell::view::sidebar::render(
            &theme,
            &view,
            search_input,
            move |action, window, cx| {
                let _ = this.update(cx, |this, cx| this.apply_action(action, window, cx));
            },
        )
    }
}

/// 无交互的静态侧栏，保留原有调用签名。
pub fn render(theme: &Theme) -> AnyElement {
    let scroll = ScrollHandle::default();
    let view = SidebarView {
        width: theme.layout.sidebar_width,
        active_rail: None,
        active_project: None,
        selected_session: None,
        projects: &[] as &[SidebarProject],
        scroll: &scroll,
        query: "",
        manager: None,
        account_name: None,
        reconnecting: false,
    };
    crate::shell::view::sidebar::render_static(theme, &view)
}
