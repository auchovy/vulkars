// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 可渲染文件树（供侧面板/主界面接线）。
//!
//! 行视觉统一由 [`crate::shell::view::side_panel`] 提供，这里只做状态到 [`FileRowView`] 的数据
//! 投影与动作接线。

use gpui::{AnyElement, Context, Div, Render, Window, prelude::*};

use crate::shell::view::side_panel::{
    FileRowView, FileTreeAction, render_file_rows, render_file_rows_static, render_file_tree_empty,
};
use theme::Theme;

use super::listing::transition_file_tree;
use super::node::FileKind;
use super::rows::{FileTreeRow, file_tree_rows};
use super::state::{
    DirectoryState, FileTreeEffect, FileTreeEvent, FileTreeState, create_file_tree_state,
};

/// 纯渲染入口：把文件树状态画成可嵌入侧面板/主界面的元素（无交互回调）。
pub fn render_file_tree(theme: &Theme, state: &FileTreeState) -> AnyElement {
    let rows = file_tree_rows(state);
    if rows.is_empty() {
        return render_tree_empty(theme, root_loading(state)).into_any_element();
    }
    let views: Vec<FileRowView<'_>> = rows.iter().map(|row| row_view(row, false)).collect();
    render_file_rows_static(theme, &views).into_any_element()
}

/// 挂在 GPUI 里的可交互文件树实体。
///
/// 交互只改写状态机并收集副作用：目录展开/折叠、文件选中。真正的目录列举由
/// 外部驱动读取 [`FileTree::take_effects`] 并回填 [`FileTreeEvent::ListLoaded`] 等事件。
pub struct FileTree {
    state: FileTreeState,
    selected: Option<String>,
    pending_effects: Vec<FileTreeEffect>,
}

impl FileTree {
    pub fn new() -> Self {
        Self {
            state: create_file_tree_state(),
            selected: None,
            pending_effects: Vec::new(),
        }
    }

    pub fn state(&self) -> &FileTreeState {
        &self.state
    }

    pub fn selected(&self) -> Option<&str> {
        self.selected.as_deref()
    }

    pub fn is_expanded(&self, dir: &str) -> bool {
        match &self.state {
            FileTreeState::Active { dirs, .. } => {
                dirs.get(dir).is_some_and(DirectoryState::expanded)
            }
            FileTreeState::Disposed => false,
        }
    }

    /// 派发一个文件树事件；返回本次转移产生的副作用，并累计到待取队列。
    pub fn dispatch(
        &mut self,
        event: FileTreeEvent,
        cx: &mut Context<Self>,
    ) -> Vec<FileTreeEffect> {
        let result = transition_file_tree(
            std::mem::replace(&mut self.state, FileTreeState::Disposed),
            event,
        );
        self.state = result.state;
        self.pending_effects.extend(result.effects.clone());
        cx.notify();
        result.effects
    }

    /// 取走尚未被驱动层消费的副作用。
    pub fn take_effects(&mut self) -> Vec<FileTreeEffect> {
        std::mem::take(&mut self.pending_effects)
    }

    pub fn select(&mut self, path: impl Into<String>, cx: &mut Context<Self>) {
        self.selected = Some(path.into());
        cx.notify();
    }

    /// 点击目录时展开/折叠；展开未列举目录会发出 `List` 副作用。
    pub fn toggle_directory(&mut self, dir: &str, cx: &mut Context<Self>) {
        let expanded = self.is_expanded(dir);
        let event = if expanded {
            FileTreeEvent::DirCollapsed {
                dir: dir.to_string(),
            }
        } else {
            FileTreeEvent::DirExpanded {
                dir: dir.to_string(),
                list: true,
            }
        };
        self.dispatch(event, cx);
    }

    pub fn reset(&mut self, cx: &mut Context<Self>) {
        self.selected = None;
        self.dispatch(FileTreeEvent::Reset, cx);
    }

    fn rows(&self) -> Vec<FileTreeRow> {
        file_tree_rows(&self.state)
    }
}

impl Default for FileTree {
    fn default() -> Self {
        Self::new()
    }
}

impl Render for FileTree {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::from_appearance(window.appearance());
        let rows = self.rows();
        if rows.is_empty() {
            return render_tree_empty(&theme, root_loading(&self.state)).into_any_element();
        }
        let views: Vec<FileRowView<'_>> = rows
            .iter()
            .map(|row| {
                let selected = self.selected.as_deref() == Some(row.path.as_str());
                row_view(row, selected)
            })
            .collect();
        let this = cx.weak_entity();
        render_file_rows(&theme, &views, move |action, _window, cx| {
            let _ = this.update(cx, |tree, cx| apply_action(tree, action, cx));
        })
        .into_any_element()
    }
}

fn row_view(row: &FileTreeRow, selected: bool) -> FileRowView<'_> {
    FileRowView {
        depth: row.depth,
        name: &row.name,
        directory: row.kind == FileKind::Directory,
        expanded: row.expanded,
        loading: row.loading,
        selected,
    }
}

fn root_loading(state: &FileTreeState) -> bool {
    match state {
        FileTreeState::Active { dirs, .. } => dirs.get("").is_some_and(DirectoryState::is_loading),
        FileTreeState::Disposed => false,
    }
}

fn render_tree_empty(theme: &Theme, loading: bool) -> Div {
    render_file_tree_empty(
        theme,
        if loading {
            "正在加载文件…"
        } else {
            "没有可显示的文件"
        },
    )
}

fn apply_action(tree: &mut FileTree, action: FileTreeAction, cx: &mut Context<FileTree>) {
    match action {
        FileTreeAction::ToggleDirectory(index) => {
            let rows = tree.rows();
            let Some(row) = rows.get(index) else {
                return;
            };
            if row.kind == FileKind::Directory {
                tree.toggle_directory(&row.dir_key, cx);
            }
        }
        FileTreeAction::SelectFile(index) => {
            let rows = tree.rows();
            let Some(row) = rows.get(index) else {
                return;
            };
            if row.kind == FileKind::File {
                tree.select(row.path.clone(), cx);
            }
        }
    }
}
