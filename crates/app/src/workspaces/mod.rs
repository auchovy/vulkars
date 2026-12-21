// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 项目与工作区清单、路径处理和文件树（对应 `packages/app/src/workspaces`）。
//!
//! 纯逻辑拆在 `paths`、`selection`、`files`；对外暴露可渲染文件树
//! [`FileTree`] 与无交互渲染入口 [`render_file_tree`]，供侧面板和主界面接线。

pub mod files;
pub mod paths;
pub mod selection;

pub use files::{
    DIRECTORY_LIST_TIMEOUT_MS, DirectoryState, FileContent, FileContentCache, FileEncoding,
    FileKind, FileNode, FileState, FileTree, FileTreeEffect, FileTreeEvent, FileTreeRow,
    FileTreeState, FileTreeTransition, MAX_FILE_CONTENT_BYTES, MAX_FILE_CONTENT_ENTRIES,
    approx_bytes, can_refresh_directory, create_file_tree_state, directory_key, file_tree_rows,
    is_directory_busy, is_directory_expanded, is_directory_loaded, is_directory_loading,
    render_file_tree, render_file_tree_header, select_directory_children,
    select_directory_error, select_tree_node, transition_file_tree, tree_key,
};
pub use paths::{
    DefaultDestination, SessionLike, WorktreeDirectory, WorkspaceDeleteInspection,
    WorkspacePathScope, WorkspaceProject, WorkspaceRef, WorkspaceStatus, comparable_path,
    contains_directory, decode_file_path, filter_workspace_inventory, get_directory, get_filename,
    get_filename_truncated, inspect_workspace_deletion, is_project_directory,
    is_workspace_directory, is_workspace_selection, managed_workspace_directories,
    merge_workspace_session_inventory, path_key, same_directory,
    sessions_for_workspace, truncate_middle, unquote_git_path, with_worktree_inventory,
    workspace_default_selection, workspace_directories, workspace_inventory,
    workspace_selection_destination, workspace_selection_directories,
};
pub use selection::{
    CreateWorktreeInput, CreateWorktreeRequest, CreateWorkspaceError, DirectoryPickerKind,
    PickerMode, PickerNode, PickerNodeKind, PickerPolicy, absolute_tree_path,
    active_tree_navigation, canonical_picker_path, clean_picker_input, current_picker_suggestions,
    directory_picker_kind, display_picker_path, join_picker_path, next_suggestion_index,
    normalize_picker_drive, normalize_picker_path, picker_absolute_input, picker_absolute_path,
    picker_exact_filename_match, picker_file_search_query, picker_parent, picker_relative_path,
    picker_root, prepare_create_worktree, selected_tree_path, shorten_picker_recent_path,
    tree_entries, tree_path_within, trim_picker_path, validate_branch_name,
    workspace_directory_conflict,
};
