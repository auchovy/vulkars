// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 首页屏幕（对应 Electron `packages/app/src/home/{route,model}.tsx` 与
//! `home/{projects,sessions}/view.tsx`）。
//!
//! 双栏布局：左侧是服务器分组、项目列表与本机草稿入口，右侧是会话搜索、
//! 分组列表与空态/加载态/错误态。界面只读模型派生的结果，所有需要 I/O 的
//! 动作写成副作用队列交给外部驱动层。

use gpui::{App, Context, Div, Entity, IntoElement, Render, Stateful, Subscription, Window};

use ui::home::screen::{
    DeleteDialogView, HomeAction, HomeBody, HomeView, RenameDialogView, SearchRowView,
    SessionGroupView, SessionRowView,
};
use ui::home::sidebar::{
    SidebarAction, SidebarGroupView, SidebarMenuItemView, SidebarProjectView, SidebarView,
};
use ui::theme::Theme;

use crate::navigation::{Navigation, Route};

use super::model::{
    HomeProjectSelection, LocalDraft, LocalProject, ProjectServer, focused_server_key,
    get_filename, latest_local_draft, local_draft_title, open_home_draft_route, path_key,
    selected_project_directories, toggle_home_project_selection,
};
use super::projects::{
    HomeProjectsState, ProjectDeleteConfirm, ProjectMenuAction, ProjectMenuContext,
    ProjectRenameDraft, ProjectRenamePlan, plan_project_rename, project_delete_dialog,
    project_groups, project_key, project_menu_items,
};
use super::sessions::{
    HOME_SESSION_LIMIT, HomeSession, HomeSessionEffect, HomeSessionRecord, HomeSessionsEvent,
    HomeSessionsMachine, HomeSessionsState, PinnedSessions, build_home_session_records,
    filter_home_sessions, group_sessions, home_session_location, home_session_search_key,
    local_day, looks_like_session_id, merge_home_session_index, merge_pinned_records,
    next_search_key, parse_home_session_index, plan_archive_session, plan_delete_session,
    plan_open_session, plan_session_rename, retain_home_sessions, search_placeholder,
    session_tree_descendants,
};

/// 项目重命名请求：界面完成校验后交给驱动层写回服务端。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectRenameRequest {
    pub server_key: String,
    pub directory: String,
    pub plan: ProjectRenamePlan,
}

struct SidebarGroup {
    key: String,
    name: String,
    collapsed: bool,
    sign_in_required: bool,
    connecting: bool,
    projects: Vec<SidebarProject>,
}

struct SidebarProject {
    key: String,
    label: String,
    selected: bool,
    unread: bool,
    menu_open: bool,
    menu_items: Vec<SidebarMenuItemView<'static>>,
}

/// 首页屏幕实体。主 agent 在路由分发处用 [`Screen::new`] 创建并按需渲染。
pub struct Screen {
    navigation: Entity<Navigation>,
    _navigation_sub: Subscription,
    pub servers: Vec<ProjectServer>,
    pub projects: Vec<LocalProject>,
    /// 待合并的远端索引分页（按到达顺序累加）。
    fetched_sessions: Vec<HomeSession>,
    /// 本地已知会话与待移除会话。
    known_sessions: Vec<HomeSession>,
    removed_ids: Vec<String>,
    pub pinned: PinnedSessions,
    pub selection: HomeProjectSelection,
    pub projects_state: HomeProjectsState,
    pub sessions: HomeSessionsMachine,
    pub search_query: String,
    pub search_focused: bool,
    pub search_highlighted: String,
    pub search_exact: Option<HomeSessionRecord>,
    pub drafts: Vec<LocalDraft>,
    pub rename_draft: Option<ProjectRenameDraft>,
    pub delete_confirm: Option<ProjectDeleteConfirm>,
    pub session_rename: Option<(String, String)>,
    pub loading: bool,
    error_message: Option<String>,
    pub project_rename_request: Option<ProjectRenameRequest>,
    project_delete_request: Option<ProjectDeleteConfirm>,
    pub add_project_requested: bool,
    pub pending_new_session_project: Option<String>,
    pub refresh_requested: bool,
    effects: Vec<HomeSessionEffect>,
}

impl Screen {
    pub fn new(cx: &mut Context<Self>, navigation: Entity<Navigation>) -> Self {
        let subscription = cx.observe(&navigation, |_, _, cx| cx.notify());
        Self {
            navigation,
            _navigation_sub: subscription,
            servers: Vec::new(),
            projects: Vec::new(),
            fetched_sessions: Vec::new(),
            known_sessions: Vec::new(),
            removed_ids: Vec::new(),
            pinned: PinnedSessions::default(),
            selection: HomeProjectSelection::default(),
            projects_state: HomeProjectsState::default(),
            sessions: HomeSessionsMachine::default(),
            search_query: String::new(),
            search_focused: false,
            search_highlighted: String::new(),
            search_exact: None,
            drafts: Vec::new(),
            rename_draft: None,
            delete_confirm: None,
            session_rename: None,
            loading: true,
            error_message: None,
            project_rename_request: None,
            project_delete_request: None,
            add_project_requested: false,
            pending_new_session_project: None,
            refresh_requested: false,
            effects: Vec::new(),
        }
    }

    pub fn set_servers(&mut self, servers: Vec<ProjectServer>, cx: &mut Context<Self>) {
        self.servers = servers;
        if focused_server_key(&self.servers, &self.selection).is_none() {
            self.selection.server = None;
        }
        cx.notify();
    }

    pub fn set_projects(&mut self, projects: Vec<LocalProject>, cx: &mut Context<Self>) {
        self.projects = projects;
        cx.notify();
    }

    pub fn set_drafts(&mut self, drafts: Vec<LocalDraft>, cx: &mut Context<Self>) {
        self.drafts = drafts;
        cx.notify();
    }

    pub fn set_pinned(&mut self, ids: Vec<String>, cx: &mut Context<Self>) {
        self.pinned = PinnedSessions::from_ids(ids);
        cx.notify();
    }

    /// 清空并替换远端索引（首次加载或重试后的分页）。
    pub fn reset_fetched_sessions(&mut self, fetched: Vec<HomeSession>, cx: &mut Context<Self>) {
        self.fetched_sessions = fetched;
        cx.notify();
    }

    pub fn append_fetched_sessions(&mut self, fetched: Vec<HomeSession>, cx: &mut Context<Self>) {
        let now = now_millis();
        let merged = retain_home_sessions(
            &[self.fetched_sessions.clone(), fetched].concat(),
            super::sessions::HOME_SESSION_INDEX_LIMIT,
            now,
        );
        self.fetched_sessions = merged;
        cx.notify();
    }

    pub fn set_known_sessions(&mut self, known: Vec<HomeSession>, cx: &mut Context<Self>) {
        self.known_sessions = known;
        cx.notify();
    }

    /// 本地移除后立即生效的待清理会话 ID（归档/删除）。
    pub fn mark_removed(&mut self, session_ids: &[String], cx: &mut Context<Self>) {
        self.removed_ids.extend(session_ids.iter().cloned());
        self.pinned.remove(session_ids);
        cx.notify();
    }

    /// 驱动层加载完成：更新状态机并按传入计数决定 ready / empty。
    pub fn sessions_loaded(&mut self, count: usize, cx: &mut Context<Self>) {
        self.loading = false;
        self.error_message = None;
        self.sessions.dispatch(HomeSessionsEvent::Loaded { count });
        cx.notify();
    }

    pub fn sessions_failed(&mut self, message: impl Into<String>, cx: &mut Context<Self>) {
        let message = message.into();
        self.loading = false;
        self.error_message = Some(message.clone());
        self.sessions
            .dispatch(HomeSessionsEvent::Failed { message });
        cx.notify();
    }

    /// 重试：清空错误并请求驱动层重新加载。
    pub fn retry(&mut self, cx: &mut Context<Self>) {
        self.loading = true;
        self.error_message = None;
        self.sessions.dispatch(HomeSessionsEvent::Reset);
        self.refresh_requested = true;
        cx.notify();
    }

    pub fn take_refresh_requested(&mut self) -> bool {
        std::mem::take(&mut self.refresh_requested)
    }

    pub fn take_effects(&mut self) -> Vec<HomeSessionEffect> {
        std::mem::take(&mut self.effects)
    }

    pub fn take_project_rename_request(&mut self) -> Option<ProjectRenameRequest> {
        self.project_rename_request.take()
    }

    /// 确认删除后交给驱动层的请求（用户点下「删除」后才会返回）。
    pub fn take_delete_confirm(&mut self) -> Option<ProjectDeleteConfirm> {
        self.project_delete_request.take()
    }

    /// 驱动层读取后重置「添加项目」请求。
    pub fn take_add_project_request(&mut self) -> bool {
        std::mem::take(&mut self.add_project_requested)
    }

    /// 供输入层更新项目重命名输入框内容。
    pub fn set_project_rename_draft(&mut self, label: String, cx: &mut Context<Self>) {
        if let Some(draft) = &mut self.rename_draft {
            draft.label = label;
            cx.notify();
        }
    }

    /// 当前服务器下的项目列表（会话与项目侧栏共用）。
    pub fn visible_projects(&self) -> Vec<LocalProject> {
        let server = focused_server_key(&self.servers, &self.selection);
        match server {
            Some(server) => self
                .projects
                .iter()
                .filter(|project| project.server_key == server)
                .cloned()
                .collect(),
            None => self.projects.clone(),
        }
    }

    /// 经过置顶排序和数量上限后的当前会话记录（按选中项目过滤）。
    pub fn visible_records(&self) -> Vec<HomeSessionRecord> {
        let now = now_millis();
        let merged = merge_home_session_index(&self.fetched_sessions, &self.known_sessions);
        let alive: Vec<HomeSession> = merged
            .into_iter()
            .filter(|session| !self.removed_ids.iter().any(|id| id == &session.id))
            .collect();
        let indexed = retain_home_sessions(&alive, HOME_SESSION_LIMIT, now);
        let directories = selected_project_directories(&self.projects, &self.selection);
        let all =
            build_home_session_records(&indexed, directories.as_deref(), &self.projects, None);
        merge_pinned_records(&all, self.pinned.ids(), HOME_SESSION_LIMIT)
    }

    /// 搜索使用的完整记录（已按选中项目过滤，但不受置顶上限影响）。
    pub fn search_records(&self) -> Vec<HomeSessionRecord> {
        let merged = merge_home_session_index(&self.fetched_sessions, &self.known_sessions);
        let alive: Vec<HomeSession> = merged
            .into_iter()
            .filter(|session| !self.removed_ids.iter().any(|id| id == &session.id))
            .collect();
        let directories = selected_project_directories(&self.projects, &self.selection);
        build_home_session_records(&alive, directories.as_deref(), &self.projects, None)
    }

    pub fn visible_groups(&self) -> Vec<super::sessions::HomeSessionGroup> {
        let now = now_millis();
        let today = local_day(now);
        let yesterday = today - 1;
        group_sessions(&self.visible_records(), self.pinned.ids(), today, yesterday)
    }

    /// 搜索框占位文案。
    pub fn search_placeholder(&self) -> String {
        let project_name = self
            .visible_projects()
            .into_iter()
            .find(|project| {
                self.selection
                    .directory
                    .as_deref()
                    .is_some_and(|directory| path_key(directory) == path_key(&project.worktree))
            })
            .map(|project| project.display_name().to_string());
        let server_label = (self.servers.len() > 1)
            .then(|| {
                self.servers
                    .iter()
                    .find(|server| self.selection.server.as_deref() == Some(server.key.as_str()))
                    .map(|server| server.name.clone())
            })
            .flatten();
        search_placeholder(project_name.as_deref(), server_label.as_deref())
    }

    fn is_search_open(&self) -> bool {
        self.search_focused && !self.search_query.trim().is_empty()
    }

    fn toggle_collapsed(&mut self, server_key: &str) {
        self.projects_state.toggle_collapsed(server_key);
    }

    fn select_project(&mut self, server_key: &str, project: &LocalProject, cx: &mut Context<Self>) {
        let server = server_key.to_string();
        if self
            .servers
            .iter()
            .find(|item| item.key == server)
            .is_some_and(|item| !item.is_ready())
        {
            return;
        }
        self.selection = toggle_home_project_selection(self.selection.clone(), &server, project);
        cx.notify();
    }

    /// 打开首页入口：最近一份草稿，没有时新建。
    pub fn open_local_draft(&mut self, cx: &mut Context<Self>) {
        let route = open_home_draft_route(&self.drafts);
        self.navigation
            .update(cx, |navigation, cx| navigation.navigate(route, cx));
        cx.notify();
    }

    /// 「新会话」按钮：优先带选中项目打开，否则与草稿入口一致。
    pub fn open_new_session(&mut self, cx: &mut Context<Self>) {
        self.pending_new_session_project = self
            .visible_projects()
            .into_iter()
            .find(|project| {
                self.selection
                    .directory
                    .as_deref()
                    .is_some_and(|directory| path_key(directory) == path_key(&project.worktree))
            })
            .map(|project| project.worktree);
        self.open_local_draft(cx);
    }

    /// 在指定项目下新建会话。
    pub fn open_project_new_session(
        &mut self,
        server_key: &str,
        directory: &str,
        cx: &mut Context<Self>,
    ) {
        self.selection = HomeProjectSelection {
            server: Some(server_key.to_string()),
            directory: Some(directory.to_string()),
        };
        self.pending_new_session_project = Some(directory.to_string());
        self.navigation.update(cx, |navigation, cx| {
            navigation.navigate(Route::NewSession { draft_id: None }, cx)
        });
        cx.notify();
    }

    pub fn open_draft(&mut self, draft_id: &str, cx: &mut Context<Self>) {
        self.navigation.update(cx, |navigation, cx| {
            navigation.navigate(
                Route::NewSession {
                    draft_id: Some(draft_id.to_string()),
                },
                cx,
            )
        });
        cx.notify();
    }

    /// 打开会话；`background` 为真时只登记副作用不跳转。
    pub fn open_session(
        &mut self,
        record: &HomeSessionRecord,
        background: bool,
        cx: &mut Context<Self>,
    ) {
        self.effects
            .push(plan_open_session(&record.session, background));
        if !background {
            let server = focused_server_key(&self.servers, &self.selection)
                .unwrap_or_else(|| record.project.server_key.clone());
            let session_id = record.session.id.clone();
            self.navigation.update(cx, |navigation, cx| {
                navigation.navigate(Route::Session { server, session_id }, cx)
            });
        }
        cx.notify();
    }

    pub fn toggle_pin(&mut self, session_id: &str, cx: &mut Context<Self>) {
        self.pinned.toggle(session_id);
        cx.notify();
    }

    /// 归档：立刻乐观移除并返回归档副作用。
    pub fn archive_session(&mut self, record: &HomeSessionRecord, cx: &mut Context<Self>) {
        let descendants: Vec<String> = self
            .search_records()
            .into_iter()
            .filter(|item| {
                item.session.directory == record.session.directory
                    && item.session.id != record.session.id
            })
            .map(|item| item.session.id)
            .collect();
        let plan = plan_archive_session(&record.session, &descendants);
        self.effects.push(plan.effect);
        self.mark_removed(&plan.session_ids, cx);
        cx.notify();
    }

    /// 取消归档：交给驱动层写回服务端后重新加载。
    pub fn unarchive_session(&mut self, session_id: &str, cx: &mut Context<Self>) {
        self.effects.push(HomeSessionEffect::Unarchive {
            session_id: session_id.to_string(),
        });
        self.removed_ids.retain(|id| id != session_id);
        cx.notify();
    }

    pub fn begin_session_rename(&mut self, session_id: &str, cx: &mut Context<Self>) {
        let current = self
            .search_records()
            .into_iter()
            .find(|record| record.session.id == session_id)
            .map(|record| record.session.title.unwrap_or_default())
            .unwrap_or_default();
        self.session_rename = Some((session_id.to_string(), current));
        cx.notify();
    }

    pub fn set_session_rename_draft(&mut self, draft: String, cx: &mut Context<Self>) {
        if let Some((_, value)) = &mut self.session_rename {
            *value = draft;
            cx.notify();
        }
    }

    pub fn commit_session_rename(&mut self, cx: &mut Context<Self>) {
        let Some((session_id, draft)) = self.session_rename.clone() else {
            return;
        };
        let current = self
            .search_records()
            .into_iter()
            .find(|record| record.session.id == session_id)
            .and_then(|record| record.session.title);
        if let Some(title) = plan_session_rename(&draft, current.as_deref()) {
            self.effects
                .push(HomeSessionEffect::Rename { session_id, title });
        }
        self.session_rename = None;
        cx.notify();
    }

    pub fn cancel_session_rename(&mut self, cx: &mut Context<Self>) {
        self.session_rename = None;
        cx.notify();
    }

    pub fn confirm_delete_session(&mut self, record: &HomeSessionRecord, cx: &mut Context<Self>) {
        let descendants = session_tree_descendants(
            &self
                .search_records()
                .into_iter()
                .map(|item| item.session)
                .collect::<Vec<_>>(),
            &record.session.id,
        );
        self.effects
            .extend(plan_delete_session(&record.session, &descendants));
        self.mark_removed(&[record.session.id.clone()], cx);
        cx.notify();
    }

    pub fn update_search(&mut self, query: String, cx: &mut Context<Self>) {
        self.search_query = query;
        self.search_highlighted.clear();
        self.search_exact = None;
        cx.notify();
    }

    pub fn focus_search(&mut self, cx: &mut Context<Self>) {
        self.search_focused = true;
        cx.notify();
    }

    pub fn close_search(&mut self, cx: &mut Context<Self>) {
        self.search_query.clear();
        self.search_focused = false;
        self.search_exact = None;
        cx.notify();
    }

    /// 驱动层按会话 ID 精确查询后的回填（已归档会话返回 `None`）。
    pub fn set_search_exact(&mut self, session: Option<HomeSession>, cx: &mut Context<Self>) {
        self.search_exact = session.and_then(|session| {
            let record = build_home_session_records(&[session], None, &self.projects, None);
            record.into_iter().next()
        });
        cx.notify();
    }

    pub fn search_active_key(&self) -> Option<String> {
        let records = self.current_search_results();
        if records
            .iter()
            .any(|record| home_session_search_key(record) == self.search_highlighted)
        {
            return Some(self.search_highlighted.clone());
        }
        records.first().map(home_session_search_key)
    }

    pub fn move_search_highlight(&mut self, delta: isize, cx: &mut Context<Self>) {
        let records = self.current_search_results();
        let active = self.search_active_key().unwrap_or_default();
        if let Some(next) = next_search_key(&records, &active, delta) {
            self.search_highlighted = next;
            cx.notify();
        }
    }

    fn current_search_results(&self) -> Vec<HomeSessionRecord> {
        let all = self.search_records();
        filter_home_sessions(&all, &self.search_query, self.search_exact.as_ref())
            .into_iter()
            .cloned()
            .collect()
    }

    pub fn open_search_active(&mut self, cx: &mut Context<Self>) {
        let active = self.search_active_key();
        let Some(active) = active else { return };
        let record = self
            .current_search_results()
            .into_iter()
            .find(|record| home_session_search_key(record) == active);
        if let Some(record) = record {
            self.open_session(&record, false, cx);
            self.close_search(cx);
        }
    }

    /// 触发项目重命名：输入为空或未变化时忽略。
    pub fn commit_project_rename(&mut self, label: &str, cx: &mut Context<Self>) {
        let Some(draft) = self.rename_draft.clone() else {
            return;
        };
        let project = self
            .projects
            .iter()
            .find(|project| {
                project.server_key == draft.server_key
                    && path_key(&project.worktree) == path_key(&draft.directory)
            })
            .cloned();
        if let Some(project) = project {
            if let Some(plan) =
                plan_project_rename(label, &project.worktree, project.display_name())
            {
                self.project_rename_request = Some(ProjectRenameRequest {
                    server_key: draft.server_key.clone(),
                    directory: draft.directory.clone(),
                    plan,
                });
            }
        }
        self.rename_draft = None;
        cx.notify();
    }

    pub fn cancel_project_rename(&mut self, cx: &mut Context<Self>) {
        self.rename_draft = None;
        cx.notify();
    }

    pub fn request_delete_project(&mut self, project: &LocalProject, cx: &mut Context<Self>) {
        if let Some(dialog) = project_delete_dialog(project) {
            self.delete_confirm = Some(ProjectDeleteConfirm {
                server_key: project.server_key.clone(),
                directory: project.worktree.clone(),
                dialog,
            });
        }
        cx.notify();
    }

    pub fn cancel_delete_project(&mut self, cx: &mut Context<Self>) {
        self.delete_confirm = None;
        cx.notify();
    }

    fn on_project_menu_action(
        &mut self,
        server_key: &str,
        project: &LocalProject,
        action: ProjectMenuAction,
        cx: &mut Context<Self>,
    ) {
        self.projects_state.close_menu();
        match action {
            ProjectMenuAction::NewSession => {
                self.open_project_new_session(server_key, &project.worktree, cx);
            }
            ProjectMenuAction::Rename => {
                self.rename_draft = Some(ProjectRenameDraft::new(server_key, project));
                cx.notify();
            }
            ProjectMenuAction::Delete => self.request_delete_project(project, cx),
            ProjectMenuAction::ClearNotifications => {
                let directory = path_key(&project.worktree);
                if let Some(item) = self.projects.iter_mut().find(|item| {
                    item.server_key == server_key && path_key(&item.worktree) == directory
                }) {
                    item.unread = false;
                }
                cx.notify();
            }
            ProjectMenuAction::ImportSession
            | ProjectMenuAction::Edit
            | ProjectMenuAction::Reveal
            | ProjectMenuAction::Close => cx.notify(),
        }
    }

    fn render_sidebar(&self, theme: &Theme, cx: &mut Context<Self>) -> Stateful<Div> {
        let groups = self.project_sidebar();
        let draft_title = latest_local_draft(&self.drafts).map(local_draft_title);
        let project_views: Vec<Vec<SidebarProjectView<'_>>> = groups
            .iter()
            .map(|group| {
                group
                    .projects
                    .iter()
                    .map(|project| SidebarProjectView {
                        key: &project.key,
                        label: &project.label,
                        selected: project.selected,
                        unread: project.unread,
                        menu_open: project.menu_open,
                        menu_items: &project.menu_items,
                    })
                    .collect()
            })
            .collect();
        let group_views: Vec<SidebarGroupView<'_>> = groups
            .iter()
            .zip(&project_views)
            .map(|(group, projects)| SidebarGroupView {
                key: &group.key,
                name: &group.name,
                collapsed: group.collapsed,
                sign_in_required: group.sign_in_required,
                connecting: group.connecting,
                projects: projects.as_slice(),
            })
            .collect();
        let view = SidebarView {
            multiple_servers: self.servers.len() > 1,
            groups: &group_views,
            draft_title: draft_title.as_deref(),
        };
        let this = cx.weak_entity();
        ui::home::sidebar::render(theme, &view, move |action, _window, cx| {
            let _ = this.update(cx, |this, cx| this.on_sidebar_action(action, cx));
        })
    }

    fn project_sidebar(&self) -> Vec<SidebarGroup> {
        project_groups(&self.servers, &self.projects)
            .into_iter()
            .map(|group| {
                let collapsed = self.projects_state.is_collapsed(&group.server.key);
                let projects =
                    group
                        .projects
                        .iter()
                        .map(|project| {
                            let key = project_key(&group.server.key, &project.worktree);
                            let menu_open = self.projects_state.is_menu_open(&key);
                            let menu_items = if menu_open {
                                project_menu_items(&ProjectMenuContext {
                                    unread: project.unread,
                                    can_import_session: false,
                                    can_reveal: false,
                                    is_global: project.is_global,
                                })
                                .into_iter()
                                .map(|item| SidebarMenuItemView {
                                    id: item.id,
                                    label: item.label,
                                    disabled: item.disabled,
                                })
                                .collect()
                            } else {
                                Vec::new()
                            };
                            let selected =
                                self.selection.server.as_deref() == Some(group.server.key.as_str())
                                    && self.selection.directory.as_deref().is_some_and(
                                        |directory| {
                                            path_key(directory) == path_key(&project.worktree)
                                        },
                                    );
                            SidebarProject {
                                key,
                                label: project.display_name().to_string(),
                                selected,
                                unread: project.unread,
                                menu_open,
                                menu_items,
                            }
                        })
                        .collect();
                SidebarGroup {
                    key: group.server.key,
                    name: group.server.name,
                    collapsed,
                    sign_in_required: group.server.sign_in_required,
                    connecting: group.server.connecting,
                    projects,
                }
            })
            .collect()
    }

    fn on_sidebar_action(&mut self, action: SidebarAction, cx: &mut Context<Self>) {
        match action {
            SidebarAction::AddProject => {
                self.add_project_requested = true;
                cx.notify();
            }
            SidebarAction::OpenDraft => self.open_local_draft(cx),
            SidebarAction::ToggleServer(server_index) => {
                let groups = project_groups(&self.servers, &self.projects);
                let Some(group) = groups.get(server_index) else {
                    return;
                };
                self.toggle_collapsed(&group.server.key);
                cx.notify();
            }
            SidebarAction::SelectProject { server, project } => {
                let groups = project_groups(&self.servers, &self.projects);
                let Some(group) = groups.get(server) else {
                    return;
                };
                let Some(item) = group.projects.get(project) else {
                    return;
                };
                self.select_project(&group.server.key, item, cx);
            }
            SidebarAction::ToggleProjectMenu { server, project } => {
                let groups = project_groups(&self.servers, &self.projects);
                let Some(group) = groups.get(server) else {
                    return;
                };
                let Some(item) = group.projects.get(project) else {
                    return;
                };
                self.projects_state
                    .toggle_menu(&project_key(&group.server.key, &item.worktree));
                cx.notify();
            }
            SidebarAction::ProjectMenuItem {
                server,
                project,
                item,
            } => {
                let groups = project_groups(&self.servers, &self.projects);
                let Some(group) = groups.get(server) else {
                    return;
                };
                let Some(project_item) = group.projects.get(project) else {
                    return;
                };
                let items = project_menu_items(&ProjectMenuContext {
                    unread: project_item.unread,
                    can_import_session: false,
                    can_reveal: false,
                    is_global: project_item.is_global,
                });
                let Some(menu_item) = items.get(item) else {
                    return;
                };
                let action = menu_item.action;
                self.on_project_menu_action(&group.server.key, project_item, action, cx);
            }
        }
    }
}

fn now_millis() -> i64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

struct SessionProjection {
    id: String,
    title: String,
    project_name: String,
    subtitle: String,
    pinned: bool,
    show_project_name: bool,
    open_tab: bool,
    menu_open: bool,
    rename_draft: Option<String>,
}

struct GroupProjection {
    title: String,
    count: usize,
    sessions: Vec<SessionProjection>,
}

struct SearchProjection {
    key: String,
    session_id: String,
    label: String,
    active: bool,
}

impl Screen {
    fn group_projections(&self, cx: &Context<Self>) -> Vec<GroupProjection> {
        let show_project_name = self.selection.directory.is_none();
        let route = self.navigation.read(cx).route();
        self.visible_groups()
            .into_iter()
            .map(|group| {
                let count = group.sessions.len();
                let sessions = group
                    .sessions
                    .into_iter()
                    .map(|record| {
                        let id = record.session.id.clone();
                        let location = home_session_location(&record.session.directory, None);
                        let mut subtitle = location.worktree;
                        if let Some(branch) = location.branch {
                            subtitle = format!("{subtitle} · {branch}");
                        }
                        let open_tab = matches!(
                            route,
                            Route::Session { session_id: active, .. } if active == &id
                        );
                        let menu_key = format!("session:{id}");
                        let rename_draft =
                            self.session_rename.as_ref().and_then(|(rename_id, draft)| {
                                (rename_id == &id).then(|| draft.clone())
                            });
                        SessionProjection {
                            title: super::model::session_label(record.session.title.as_deref()),
                            project_name: record.project_name,
                            subtitle,
                            pinned: self.pinned.is_pinned(&id),
                            show_project_name,
                            open_tab,
                            menu_open: self.projects_state.is_menu_open(&menu_key),
                            rename_draft,
                            id,
                        }
                    })
                    .collect();
                GroupProjection {
                    title: group.title,
                    count,
                    sessions,
                }
            })
            .collect()
    }

    fn search_projections(&self) -> Vec<SearchProjection> {
        let active = self.search_active_key();
        self.current_search_results()
            .iter()
            .map(|record| {
                let key = home_session_search_key(record);
                SearchProjection {
                    active: active.as_deref() == Some(key.as_str()),
                    label: format!(
                        "{}  ·  {}",
                        super::model::session_label(record.session.title.as_deref()),
                        record.project_name
                    ),
                    session_id: record.session.id.clone(),
                    key,
                }
            })
            .collect()
    }

    fn handle_action(&mut self, action: HomeAction, cx: &mut Context<Self>) {
        match action {
            HomeAction::SearchFocus => self.focus_search(cx),
            HomeAction::NewSession => self.open_new_session(cx),
            HomeAction::Retry => self.retry(cx),
            HomeAction::OpenSession(id) => {
                if let Some(record) = self
                    .search_records()
                    .into_iter()
                    .find(|record| record.session.id == id)
                {
                    self.open_session(&record, false, cx);
                    if self.is_search_open() {
                        self.close_search(cx);
                    }
                }
            }
            HomeAction::ToggleSessionMenu(id) => {
                self.projects_state.toggle_menu(&format!("session:{id}"));
                cx.notify();
            }
            HomeAction::TogglePin(id) => self.toggle_pin(&id, cx),
            HomeAction::ArchiveSession(id) => {
                if let Some(record) = self
                    .search_records()
                    .into_iter()
                    .find(|record| record.session.id == id)
                {
                    self.archive_session(&record, cx);
                }
            }
            HomeAction::BeginRename(id) => self.begin_session_rename(&id, cx),
            HomeAction::CommitRename => {
                if let Some(draft) = self.rename_draft.clone() {
                    self.commit_project_rename(&draft.label, cx);
                } else {
                    self.commit_session_rename(cx);
                }
            }
            HomeAction::CancelRename => {
                if self.rename_draft.is_some() {
                    self.cancel_project_rename(cx);
                } else {
                    self.cancel_session_rename(cx);
                }
            }
            HomeAction::CancelDelete => self.cancel_delete_project(cx),
            HomeAction::ConfirmDelete => {
                self.project_delete_request = self.delete_confirm.take();
                cx.notify();
            }
        }
    }
}

impl Render for Screen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::from_appearance(window.appearance());
        let sidebar = self.render_sidebar(&theme, cx);
        let placeholder = self.search_placeholder();
        let search_open = self.is_search_open();
        let query = self.search_query.trim();

        let groups = if query.is_empty() {
            self.group_projections(cx)
        } else {
            Vec::new()
        };
        let search_rows = if query.is_empty() {
            Vec::new()
        } else {
            self.search_projections()
        };

        let session_views: Vec<Vec<SessionRowView<'_>>> = groups
            .iter()
            .map(|group| {
                group
                    .sessions
                    .iter()
                    .map(|session| SessionRowView {
                        id: &session.id,
                        title: &session.title,
                        project_name: &session.project_name,
                        subtitle: &session.subtitle,
                        pinned: session.pinned,
                        show_project_name: session.show_project_name,
                        open_tab: session.open_tab,
                        menu_open: session.menu_open,
                        rename_draft: session.rename_draft.as_deref(),
                    })
                    .collect()
            })
            .collect();
        let group_views: Vec<SessionGroupView<'_>> = groups
            .iter()
            .zip(&session_views)
            .map(|(group, sessions)| SessionGroupView {
                title: &group.title,
                count: group.count,
                sessions,
            })
            .collect();
        let search_views: Vec<SearchRowView<'_>> = search_rows
            .iter()
            .map(|row| SearchRowView {
                key: &row.key,
                session_id: &row.session_id,
                label: &row.label,
                active: row.active,
            })
            .collect();

        let body = if !query.is_empty() {
            HomeBody::Search {
                query,
                rows: &search_views,
            }
        } else {
            match &self.sessions.state {
                HomeSessionsState::Loading => HomeBody::Loading,
                HomeSessionsState::Error { message, .. } => HomeBody::Error {
                    message: message.as_str(),
                },
                HomeSessionsState::Empty => HomeBody::Empty,
                HomeSessionsState::Ready { .. } => HomeBody::Ready {
                    groups: &group_views,
                },
            }
        };
        let search_hint = if self.search_active_key().is_some() {
            "Enter 打开 · Esc 关闭"
        } else {
            "Esc 关闭"
        };
        let rename = self.rename_draft.as_ref().map(|draft| RenameDialogView {
            label: &draft.label,
        });
        let delete = self
            .delete_confirm
            .as_ref()
            .map(|confirm| DeleteDialogView {
                title: &confirm.dialog.title,
                description: &confirm.dialog.description,
                cancel_label: &confirm.dialog.cancel_label,
                confirm_label: &confirm.dialog.confirm_label,
            });

        let view = HomeView {
            search_placeholder: &placeholder,
            search_value: &self.search_query,
            search_open,
            search_hint,
            body,
            rename,
            delete,
        };
        let weak = cx.weak_entity();
        let on_action = move |action: HomeAction, _window: &mut Window, cx: &mut App| {
            let _ = weak.update(cx, |screen, cx| screen.handle_action(action, cx));
        };
        ui::home::screen::render(&theme, &view, sidebar, on_action)
    }
}

/// 侧栏项目行使用的外部驱动标记：需要选择目录时读取该字段。
pub fn sidebar_has_projects(projects: &[LocalProject]) -> bool {
    projects
        .iter()
        .any(|project| !get_filename(&project.worktree).is_empty())
}

/// 保留给外部导航辅助：当前是否处于首页路由。
pub fn is_home_route(route: &Route) -> bool {
    matches!(route, Route::Home)
}

/// 过滤无效的搜索 ID 查询，保证只对形如 `ses_...` 的值发起精确查询。
pub fn should_lookup_session_id(query: &str) -> bool {
    looks_like_session_id(query.trim())
}

/// 导出给屏幕外部读取索引分页常量（对应 `HOME_V2_SESSION_PAGE_LIMIT`）。
pub fn fetched_page_limit() -> usize {
    super::sessions::HOME_V2_SESSION_PAGE_LIMIT
}

/// 解析远端分页并在客户端先过滤不可见项。
pub fn accept_fetched_page(page: Vec<HomeSession>) -> Vec<HomeSession> {
    parse_home_session_index(&page)
}

/// 首页静默错误态文案（当前无需展示额外文案时返回 `None`）。
pub fn home_error_banner(message: Option<&str>) -> Option<String> {
    message.map(str::to_string)
}
