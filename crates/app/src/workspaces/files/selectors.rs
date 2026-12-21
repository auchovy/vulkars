// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 文件树视图选择器（`tree-machine.ts` 后半部分）。

use super::node::FileNode;
use super::state::{DirectoryState, FileTreeState, tree_key};

pub fn is_directory_expanded(entry: Option<&DirectoryState>) -> bool {
    entry.is_some_and(DirectoryState::expanded)
}

pub fn is_directory_loaded(entry: Option<&DirectoryState>) -> bool {
    entry.is_some_and(DirectoryState::is_loaded)
}

pub fn is_directory_loading(entry: Option<&DirectoryState>) -> bool {
    entry.is_some_and(DirectoryState::is_loading)
}

pub fn select_directory_error(entry: Option<&DirectoryState>) -> Option<&str> {
    entry.and_then(DirectoryState::error)
}

/// 已列举目录的子节点（保持列举顺序；节点缺失时跳过）。
pub fn select_directory_children<'a>(
    state: &'a FileTreeState,
    dir: &str,
) -> Vec<&'a FileNode> {
    let FileTreeState::Active { nodes, dirs, .. } = state else {
        return Vec::new();
    };
    let Some(children) = dirs.get(dir).and_then(DirectoryState::children) else {
        return Vec::new();
    };
    children
        .iter()
        .filter_map(|path| nodes.get(path))
        .collect()
}

pub fn select_tree_node<'a>(state: &'a FileTreeState, path: &str) -> Option<&'a FileNode> {
    let FileTreeState::Active { nodes, .. } = state else {
        return None;
    };
    nodes.get(path)
}

/// 观察者变更是否应触发该目录重载：已列举或正在列举。
pub fn can_refresh_directory(state: &FileTreeState, dir: &str) -> bool {
    let FileTreeState::Active { dirs, .. } = state else {
        return false;
    };
    dirs.get(dir)
        .is_some_and(|entry| entry.is_loaded() || entry.is_loading())
}

/// 目录是否正在列举；驱动层的 `list_dir` 调用者要等到它不为忙。
pub fn is_directory_busy(state: &FileTreeState, dir: &str) -> bool {
    let FileTreeState::Active { dirs, .. } = state else {
        return false;
    };
    dirs.get(dir).is_some_and(DirectoryState::is_loading)
}

/// 把目录列举结果规范成树键，供驱动层 `list_dir` 落键使用。
pub fn directory_key(path: &str) -> String {
    tree_key(path)
}
