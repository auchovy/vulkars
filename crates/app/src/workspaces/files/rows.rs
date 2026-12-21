// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 可见文件树行的摊平投影。

use std::collections::BTreeMap;

use super::node::FileKind;
use super::selectors::select_directory_children;
use super::state::{DirectoryState, FileTreeState, tree_key};

/// 文件树视图中的一行（已按展开状态摊平）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileTreeRow {
    pub path: String,
    pub name: String,
    pub kind: FileKind,
    /// 目录的树键（`""` 表示根目录）；文件行同样携带所属目录键便于高亮判断。
    pub dir_key: String,
    pub depth: usize,
    pub expanded: bool,
    pub loading: bool,
}

/// 把状态机状态摊平成可见行：只进入已展开且有已列举子项的目录。
pub fn file_tree_rows(state: &FileTreeState) -> Vec<FileTreeRow> {
    let FileTreeState::Active { dirs, .. } = state else {
        return Vec::new();
    };
    let mut rows = Vec::new();
    collect_rows(state, dirs, "", 0, &mut rows, 0);
    rows
}

fn collect_rows(
    state: &FileTreeState,
    dirs: &BTreeMap<String, DirectoryState>,
    dir: &str,
    depth: usize,
    rows: &mut Vec<FileTreeRow>,
    guard: usize,
) {
    if guard > 64 {
        return;
    }
    for node in select_directory_children(state, dir) {
        let is_dir = node.is_directory();
        let key = tree_key(&node.path);
        let entry = if is_dir { dirs.get(&key) } else { None };
        if is_dir {
            let expanded = entry.is_some_and(DirectoryState::expanded);
            rows.push(FileTreeRow {
                path: node.path.clone(),
                name: node.name.clone(),
                kind: FileKind::Directory,
                dir_key: key.clone(),
                depth,
                expanded,
                loading: entry.is_some_and(DirectoryState::is_loading),
            });
            if expanded && entry.is_some_and(DirectoryState::is_loaded) {
                collect_rows(state, dirs, &key, depth + 1, rows, guard + 1);
            }
        } else {
            rows.push(FileTreeRow {
                path: node.path.clone(),
                name: node.name.clone(),
                kind: FileKind::File,
                dir_key: dir.to_string(),
                depth,
                expanded: false,
                loading: false,
            });
        }
    }
}

/// 根目录下的第一层子节点（用于判断空树）。
pub fn has_root_children(state: &FileTreeState) -> bool {
    !select_directory_children(state, "").is_empty()
}
