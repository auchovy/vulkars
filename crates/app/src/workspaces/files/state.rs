// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 目录状态与文件树状态定义（`tree-machine.ts` 的状态与事件）。

use std::collections::BTreeMap;

use super::node::FileNode;

/// 单个目录列举的超时兜底（毫秒），防止挂起的服务器让目录永远显示加载中。
pub const DIRECTORY_LIST_TIMEOUT_MS: u64 = 30_000;

/// 单个目录的列举生命周期；`expanded` 在所有状态下都保留（折叠不丢弃已列举条目）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DirectoryState {
    Idle {
        expanded: bool,
    },
    Loading {
        expanded: bool,
        attempt: u32,
        dirty: bool,
    },
    Ready {
        expanded: bool,
        children: Vec<String>,
    },
    Refreshing {
        expanded: bool,
        children: Vec<String>,
        attempt: u32,
        dirty: bool,
    },
    Failed {
        expanded: bool,
        error: Option<String>,
    },
}

impl DirectoryState {
    pub fn expanded(&self) -> bool {
        match self {
            Self::Idle { expanded }
            | Self::Loading { expanded, .. }
            | Self::Ready { expanded, .. }
            | Self::Refreshing { expanded, .. }
            | Self::Failed { expanded, .. } => *expanded,
        }
    }

    pub(super) fn set_expanded(&self, expanded: bool) -> Self {
        match self {
            Self::Idle { .. } => Self::Idle { expanded },
            Self::Loading {
                attempt, dirty, ..
            } => Self::Loading {
                expanded,
                attempt: *attempt,
                dirty: *dirty,
            },
            Self::Ready { children, .. } => Self::Ready {
                expanded,
                children: children.clone(),
            },
            Self::Refreshing {
                children,
                attempt,
                dirty,
                ..
            } => Self::Refreshing {
                expanded,
                children: children.clone(),
                attempt: *attempt,
                dirty: *dirty,
            },
            Self::Failed { error, .. } => Self::Failed {
                expanded,
                error: error.clone(),
            },
        }
    }

    /// 已列举过的子路径（`Ready` 或 `Refreshing`）。
    pub fn children(&self) -> Option<&[String]> {
        match self {
            Self::Ready { children, .. } | Self::Refreshing { children, .. } => Some(children),
            _ => None,
        }
    }

    pub fn is_loaded(&self) -> bool {
        matches!(self, Self::Ready { .. } | Self::Refreshing { .. })
    }

    pub fn is_loading(&self) -> bool {
        matches!(self, Self::Loading { .. } | Self::Refreshing { .. })
    }

    pub fn error(&self) -> Option<&str> {
        match self {
            Self::Failed { error, .. } => error.as_deref(),
            _ => None,
        }
    }

    pub(super) fn busy_attempt(&self) -> Option<(u32, bool)> {
        match self {
            Self::Loading { attempt, dirty, .. } | Self::Refreshing { attempt, dirty, .. } => {
                Some((*attempt, *dirty))
            }
            _ => None,
        }
    }
}

/// 一棵工作区的文件树。`epoch` 统计工作区重置次数；`issued` 跨重置连续递增，
/// 保证重置前或目录被裁剪后发出的结果永不匹配后续尝试。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileTreeState {
    Active {
        epoch: u32,
        issued: u32,
        nodes: BTreeMap<String, FileNode>,
        dirs: BTreeMap<String, DirectoryState>,
    },
    Disposed,
}

impl FileTreeState {
    pub fn active(&self) -> bool {
        matches!(self, Self::Active { .. })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileTreeEvent {
    ListRequested {
        dir: String,
        force: bool,
    },
    DirExpanded {
        dir: String,
        list: bool,
    },
    DirCollapsed {
        dir: String,
    },
    ListLoaded {
        dir: String,
        attempt: u32,
        nodes: Vec<FileNode>,
    },
    ListFailed {
        dir: String,
        attempt: u32,
        error: String,
    },
    ListTimedOut {
        dir: String,
        attempt: u32,
    },
    Reset,
    Disposed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileTreeEffect {
    List {
        dir: String,
        attempt: u32,
        timeout_ms: u64,
    },
    NotifyError {
        message: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileTreeTransition {
    pub state: FileTreeState,
    pub effects: Vec<FileTreeEffect>,
}

/// 初始状态：根目录（`""`）默认展开但尚未列举。
pub fn create_file_tree_state() -> FileTreeState {
    let mut dirs = BTreeMap::new();
    dirs.insert(
        String::new(),
        DirectoryState::Idle { expanded: true },
    );
    FileTreeState::Active {
        epoch: 0,
        issued: 0,
        nodes: BTreeMap::new(),
        dirs,
    }
}

/// 文件节点路径与目录键之间的比较键：服务器目录路径带平台分隔符，
/// 驱动层按 `normalize_dir` 建键，这里把反斜杠统一成 `/` 并去掉尾斜杠。
pub fn tree_key(path: &str) -> String {
    path.replace('\\', "/").trim_end_matches('/').to_string()
}
