// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 左侧导航栏（对应 `packages/app/src/shell/replica/sidebar.tsx` 与
//! `primary-nav.tsx`）。
//!
//! 视觉组件位于 [`ui::sidebar`]，这里保留实体状态、数据投影与动作接线。
//! 同时保留无参的 [`render`] 供静态演示调用。[`Sidebar`] 实体观察
//! [`Navigation`] 并在点击后通过 `Navigation::navigate` 切换路由。

use gpui::{AnyElement, Context, Entity, Pixels, Render, Window, prelude::*};

use crate::navigation::{Navigation, Route};
use ui::icons::Icon;
use ui::sidebar::{
    RailDestination, SidebarAction, SidebarProjectData, SidebarSessionData,
    SidebarView,
};
use ui::theme::Theme;

/// 一级导航目的地，对应 `primary-nav.tsx` 的 `DESTINATIONS`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidebarDestination {
    Home,
    NewSession,
    Inbox,
    Scheduled,
    Explore,
    Knowledge,
    Settings,
}

impl SidebarDestination {
    pub const PRIMARY: [Self; 6] = [
        Self::Home,
        Self::NewSession,
        Self::Inbox,
        Self::Scheduled,
        Self::Explore,
        Self::Knowledge,
    ];

    /// 侧栏顶部实际展示的四个目的地，顺序与 Electron 一致。
    pub const RAIL: [Self; 4] = [
        Self::Inbox,
        Self::Scheduled,
        Self::Knowledge,
        Self::Explore,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Home => "首页",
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
            Self::Home => "home",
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
            Self::Home => Route::Home,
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
            Self::Home => matches!(route, Route::Home),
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
            Self::Home | Self::NewSession | Self::Settings => None,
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
    pub fn new(
        server: impl Into<String>,
        id: impl Into<String>,
        title: impl Into<String>,
    ) -> Self {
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

/// 观察导航状态的侧栏实体。
pub struct Sidebar {
    navigation: Entity<Navigation>,
    model: SidebarModel,
    width: Pixels,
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
        self.model = model;
        cx.notify();
    }

    fn apply_action(&mut self, action: SidebarAction, cx: &mut Context<Self>) {
        match action {
            SidebarAction::NewSession => {
                self.navigate(Route::NewSession { draft_id: None }, cx);
            }
            SidebarAction::Navigate(destination) => {
                let destination = SidebarDestination::from(destination);
                self.navigate(destination.route(), cx);
            }
            SidebarAction::ToggleProject(index) => {
                if let Some(project) = self.model.projects.get_mut(index) {
                    project.expanded = !project.expanded;
                    cx.notify();
                }
            }
            SidebarAction::OpenSession { project, session } => {
                if let Some(route) = self.session_route(project, session) {
                    self.navigate(route, cx);
                }
            }
            SidebarAction::Settings => {
                self.navigate(Route::Settings { page: None }, cx);
            }
        }
    }

    fn navigate(&self, route: Route, cx: &mut Context<Self>) {
        self.navigation.update(cx, |navigation, cx| {
            navigation.navigate(route, cx);
        });
    }

    fn session_route(&self, project: usize, session: usize) -> Option<Route> {
        let session = self
            .model
            .projects
            .get(project)?
            .sessions
            .get(session)?;
        Some(session.route())
    }

    fn active_rail(route: &Route) -> Option<RailDestination> {
        SidebarDestination::RAIL
            .into_iter()
            .find(|destination| destination.is_active(route))
            .and_then(SidebarDestination::rail)
    }

    fn selection(
        model: &SidebarModel,
        route: &Route,
    ) -> Option<(usize, usize)> {
        let Route::Session { server, session_id } = route else {
            return None;
        };
        model
            .projects
            .iter()
            .enumerate()
            .find_map(|(project_index, project)| {
                project
                    .sessions
                    .iter()
                    .position(|session| {
                        &session.server == server && &session.id == session_id
                    })
                    .map(|session_index| (project_index, session_index))
            })
    }
}

impl Render for Sidebar {
    fn render(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = Theme::from_appearance(window.appearance());
        let (active_rail, active_project, selected_session) = {
            let route = self.navigation.read(cx).route();
            let selected = Sidebar::selection(&self.model, route);
            (
                Sidebar::active_rail(route),
                selected.map(|(project, _)| project),
                selected,
            )
        };
        let view = SidebarView {
            width: self.width,
            active_rail,
            active_project,
            selected_session,
            projects: &self.model.projects,
            account_name: self.model.account_name.as_deref(),
            reconnecting: self.model.reconnecting,
        };
        let this = cx.weak_entity();
        ui::sidebar::render(&theme, &view, move |action, _window, cx| {
            let _ = this.update(cx, |this, cx| this.apply_action(action, cx));
        })
    }
}

/// 无交互的静态侧栏，保留原有调用签名。
pub fn render(theme: &Theme) -> AnyElement {
    let view = SidebarView {
        width: theme.layout.sidebar_width,
        active_rail: None,
        active_project: None,
        selected_session: None,
        projects: &[] as &[SidebarProject],
        account_name: None,
        reconnecting: false,
    };
    ui::sidebar::render_static(theme, &view)
}
