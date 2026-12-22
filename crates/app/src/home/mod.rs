// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 首页（对应 `packages/app/src/home`）。
//!
//! - [`model`]：首页共享模型（本机草稿入口、服务器/项目选择、路径与文案辅助）。
//! - [`projects`]：项目列表的服务器分组、折叠、菜单项与重命名/删除确认模型。
//! - [`sessions`]：会话索引、过滤排序、置顶、归档/打开、分组与加载状态机。
//! - [`screen`]：对外的 [`Screen`] 屏幕实体。

pub mod model;
pub mod projects;
pub mod screen;
pub mod sessions;
pub(crate) mod view;

pub use model::{
    HomeProjectSelection, LocalDraft, LocalProject, ProjectServer, focused_server,
    focused_server_key, latest_local_draft, local_draft_title, open_home_draft_route,
    selected_project, selected_project_directories, session_label, toggle_home_project_selection,
};
pub use projects::{
    HomeProjectsState, ProjectDeleteConfirm, ProjectDeleteDialog, ProjectGroup, ProjectMenuAction,
    ProjectMenuContext, ProjectMenuItem, ProjectRenameDraft, ProjectRenamePlan, can_delete_project,
    plan_project_rename, project_delete_dialog, project_groups, project_menu_items,
};
pub use screen::{ProjectRenameRequest, Screen};
pub use sessions::{
    HOME_SESSION_INDEX_LIMIT, HOME_SESSION_LIMIT, HOME_V2_SESSION_PAGE_LIMIT, HomeSession,
    HomeSessionArchivePlan, HomeSessionEffect, HomeSessionGroup, HomeSessionGroupId,
    HomeSessionLocation, HomeSessionRecord, HomeSessionsEvent, HomeSessionsMachine,
    HomeSessionsState, PinnedSessions, SESSION_RECENT_LIMIT, SESSION_RECENT_WINDOW,
    build_home_session_records, compare_session_time, filter_home_sessions, group_sessions,
    home_project_for_session, home_session_location, home_session_search_key, local_day,
    looks_like_session_id, merge_home_session_index, merge_pinned_records, next_search_key,
    order_by_session_place, parse_home_session_index, plan_archive_session, plan_delete_session,
    plan_open_session, plan_session_rename, remove_session_records, retain_home_sessions,
    search_placeholder, session_place, session_tree_descendants, transition_home_sessions,
};
