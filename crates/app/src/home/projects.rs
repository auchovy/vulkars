// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 首页项目列表模型（对应 Electron `packages/app/src/home/projects/`）。
//!
//! 负责按服务器分组、服务器折叠、项目菜单项（含重命名与删除）以及
//! 重命名/删除前的确认数据。全部为纯逻辑，界面只读取派生结果。

use std::collections::BTreeSet;

use super::model::{LocalProject, ProjectServer, get_filename};

/// 内置全局项目的 ID，不允许删除。
pub const PROJECT_GLOBAL_ID: &str = "global";

/// 一个服务器下的项目分组。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectGroup {
    pub server: ProjectServer,
    pub projects: Vec<LocalProject>,
}

/// 按服务器顺序分组；只有需要登录/连接的服务器在没有项目时也保留，
/// 以便首页显示登录入口。
pub fn project_groups(servers: &[ProjectServer], projects: &[LocalProject]) -> Vec<ProjectGroup> {
    servers
        .iter()
        .filter_map(|server| {
            let items: Vec<LocalProject> = projects
                .iter()
                .filter(|project| project.server_key == server.key)
                .cloned()
                .collect();
            if items.is_empty() && !server.sign_in_required && !server.connecting {
                return None;
            }
            Some(ProjectGroup {
                server: server.clone(),
                projects: items,
            })
        })
        .collect()
}

/// 项目在菜单与折叠状态中的复合键。
pub fn project_key(server_key: &str, worktree: &str) -> String {
    format!("{server_key}\0{worktree}")
}

/// 项目列表交互状态：折叠的服务器与当前打开的项目菜单。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HomeProjectsState {
    pub collapsed_servers: BTreeSet<String>,
    pub open_menu: Option<String>,
}

impl HomeProjectsState {
    pub fn is_collapsed(&self, server_key: &str) -> bool {
        self.collapsed_servers.contains(server_key)
    }

    pub fn set_collapsed(&mut self, server_key: &str, collapsed: bool) {
        if collapsed {
            self.collapsed_servers.insert(server_key.to_string());
        } else {
            self.collapsed_servers.remove(server_key);
        }
    }

    pub fn toggle_collapsed(&mut self, server_key: &str) {
        let collapsed = !self.is_collapsed(server_key);
        self.set_collapsed(server_key, collapsed);
    }

    /// 服务器展开时的项目列表；折叠时返回 `None`。
    pub fn visible_projects<'a>(&self, group: &'a ProjectGroup) -> Option<&'a [LocalProject]> {
        if self.is_collapsed(&group.server.key) {
            None
        } else {
            Some(&group.projects)
        }
    }

    pub fn is_menu_open(&self, key: &str) -> bool {
        self.open_menu.as_deref() == Some(key)
    }

    pub fn toggle_menu(&mut self, key: &str) {
        if self.is_menu_open(key) {
            self.open_menu = None;
        } else {
            self.open_menu = Some(key.to_string());
        }
    }

    pub fn close_menu(&mut self) {
        self.open_menu = None;
    }
}

/// 项目菜单动作。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProjectMenuAction {
    NewSession,
    ImportSession,
    Rename,
    Edit,
    Reveal,
    ClearNotifications,
    Close,
    Delete,
}

/// 一条项目菜单项。`separated` 表示该项上方画分隔线。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectMenuItem {
    pub id: &'static str,
    pub action: ProjectMenuAction,
    pub label: &'static str,
    pub disabled: bool,
    pub separated: bool,
}

/// 构建项目菜单需要的上下文。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProjectMenuContext {
    pub unread: bool,
    pub can_import_session: bool,
    pub can_reveal: bool,
    pub is_global: bool,
}

/// 构建项目菜单项（网页下拉与桌面平台菜单共用同一份顺序）。
pub fn project_menu_items(context: &ProjectMenuContext) -> Vec<ProjectMenuItem> {
    let mut items = vec![
        ProjectMenuItem {
            id: "new-session",
            action: ProjectMenuAction::NewSession,
            label: "新建会话",
            disabled: false,
            separated: false,
        },
        ProjectMenuItem {
            id: "import",
            action: ProjectMenuAction::ImportSession,
            label: "导入会话",
            disabled: false,
            separated: false,
        },
        ProjectMenuItem {
            id: "rename",
            action: ProjectMenuAction::Rename,
            label: "重命名",
            // 服务端尚无项目重命名协议，禁用入口避免点击后无反应。
            disabled: true,
            separated: false,
        },
        ProjectMenuItem {
            id: "edit",
            action: ProjectMenuAction::Edit,
            label: "编辑项目",
            disabled: true,
            separated: false,
        },
        ProjectMenuItem {
            id: "reveal",
            action: ProjectMenuAction::Reveal,
            label: "在文件管理器中显示",
            disabled: false,
            separated: false,
        },
        ProjectMenuItem {
            id: "clear-notifications",
            action: ProjectMenuAction::ClearNotifications,
            label: "清除通知",
            disabled: !context.unread,
            separated: false,
        },
        ProjectMenuItem {
            id: "close",
            action: ProjectMenuAction::Close,
            label: "关闭",
            disabled: false,
            separated: false,
        },
    ];

    if !context.can_import_session {
        items.retain(|item| item.action != ProjectMenuAction::ImportSession);
    }
    if !context.can_reveal {
        items.retain(|item| item.action != ProjectMenuAction::Reveal);
    }
    if !context.is_global {
        items.push(ProjectMenuItem {
            id: "delete",
            action: ProjectMenuAction::Delete,
            label: "删除项目…",
            // 服务端尚无项目删除协议，禁用入口避免点击后无反应。
            disabled: true,
            separated: true,
        });
    }
    items
}

/// 一次项目重命名写入的结果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectRenamePlan {
    /// 写回服务端的名字；空字符串表示清除自定义名称（恢复为目录名）。
    pub name: String,
    /// 写回成功后的显示名。
    pub display_name: String,
}

/// 计算重命名写入值；空输入或没有变化时返回 `None`。
pub fn plan_project_rename(
    label: &str,
    worktree: &str,
    current_display: &str,
) -> Option<ProjectRenamePlan> {
    let next = label.trim();
    if next.is_empty() || next == current_display.trim() {
        return None;
    }
    let directory_name = get_filename(worktree);
    if next == directory_name {
        return Some(ProjectRenamePlan {
            name: String::new(),
            display_name: directory_name.to_string(),
        });
    }
    Some(ProjectRenamePlan {
        name: next.to_string(),
        display_name: next.to_string(),
    })
}

/// 内置全局项目不能删除；其余项目移到回收站。
pub fn can_delete_project(project: &LocalProject) -> bool {
    !project.is_global && project.id.as_deref() != Some(PROJECT_GLOBAL_ID)
}

/// 删除项目确认框的数据（对应 `project.delete.*` 文案键）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectDeleteDialog {
    pub title: &'static str,
    pub description: String,
    pub confirm_label: &'static str,
    pub cancel_label: &'static str,
}

pub fn project_delete_dialog(project: &LocalProject) -> Option<ProjectDeleteDialog> {
    if !can_delete_project(project) {
        return None;
    }
    Some(ProjectDeleteDialog {
        title: "删除项目",
        description: format!(
            "将「{}」及其全部会话移到回收站？7 天内可以恢复，之后自动永久删除；本地目录不会被删除。",
            project.display_name()
        ),
        confirm_label: "删除项目",
        cancel_label: "取消",
    })
}

/// 重命名对话框草稿状态。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectRenameDraft {
    pub server_key: String,
    pub directory: String,
    pub label: String,
}

impl ProjectRenameDraft {
    pub fn new(server_key: &str, project: &LocalProject) -> Self {
        Self {
            server_key: server_key.to_string(),
            directory: project.worktree.clone(),
            label: project.display_name().to_string(),
        }
    }
}

/// 项目删除确认状态。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectDeleteConfirm {
    pub server_key: String,
    pub directory: String,
    pub dialog: ProjectDeleteDialog,
}
