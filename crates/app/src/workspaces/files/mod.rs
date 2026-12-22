// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 工作区文件树模型与可渲染组件（对应 `packages/app/src/workspaces/files/`：
//! `tree-machine.ts`、`content-cache.ts`、`types.ts` 与 `model.tsx`）。
//!
//! 文件树生命周期被建模为显式状态机：[`transition_file_tree`] 是纯函数，
//! 返回新状态与副作用列表；[`FileTree`] 是挂在 GPUI 上的可渲染实体，负责把
//! 点击转换回状态机事件，真正的文件列表 I/O 由驱动层（主 agent 接线）消费。
//!
//! 子模块按职责拆分为节点类型（`node`）、内容缓存（`cache`）、状态定义（`state`）、
//! 状态机转移（`listing`）、视图选择器（`selectors`）、可见行投影（`rows`）与渲染
//! 接线（`render`）；本模块保留原有公开路径。

mod cache;
mod listing;
mod node;
mod render;
mod rows;
mod selectors;
mod state;

pub use cache::{FileContentCache, MAX_FILE_CONTENT_BYTES, MAX_FILE_CONTENT_ENTRIES, approx_bytes};
pub use listing::transition_file_tree;
pub use node::{
    ChangeSide, FileContent, FileEncoding, FileKind, FileNode, FileSelection, FileState,
    SelectedLineRange, selection_from_lines,
};
pub use render::{FileTree, render_file_tree};
pub use rows::{FileTreeRow, file_tree_rows, has_root_children};
pub use selectors::{
    can_refresh_directory, directory_key, is_directory_busy, is_directory_expanded,
    is_directory_loaded, is_directory_loading, select_directory_children, select_directory_error,
    select_tree_node,
};
pub use state::{
    DIRECTORY_LIST_TIMEOUT_MS, DirectoryState, FileTreeEffect, FileTreeEvent, FileTreeState,
    FileTreeTransition, create_file_tree_state, tree_key,
};
pub use crate::shell::view::side_panel::render_file_tree_header;
