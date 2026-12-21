// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 基础节点与内容类型（对应 `packages/app/src/workspaces/files/types.ts`）。

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileKind {
    File,
    Directory,
}

/// 服务器返回的文件树节点（`FileNode`）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileNode {
    pub path: String,
    pub name: String,
    pub kind: FileKind,
}

impl FileNode {
    pub fn file(path: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            name: name.into(),
            kind: FileKind::File,
        }
    }

    pub fn directory(path: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            name: name.into(),
            kind: FileKind::Directory,
        }
    }

    pub fn is_directory(&self) -> bool {
        self.kind == FileKind::Directory
    }
}

/// 内容编码；与 `FileContent.encoding` 对应。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileEncoding {
    Text,
    Base64,
}

/// 文件内容视图（对应插件 SDK 的 `FileContent`，只保留缓存记账需要的字段）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileContent {
    pub content: String,
    pub encoding: FileEncoding,
    pub bytes_len: Option<usize>,
    pub diff_chars: usize,
    pub patch_chars: usize,
}

impl FileContent {
    pub fn text(content: impl Into<String>) -> Self {
        Self {
            content: content.into(),
            encoding: FileEncoding::Text,
            bytes_len: None,
            diff_chars: 0,
            patch_chars: 0,
        }
    }
}

/// 文件在内容机器中的状态，五种变体与 `types.ts` 的 `FileState` 一一对应。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileState {
    Loading {
        path: String,
        name: String,
    },
    Ready {
        path: String,
        name: String,
        content: FileContent,
    },
    Refreshing {
        path: String,
        name: String,
        content: FileContent,
    },
    Missing {
        path: String,
        name: String,
        error: String,
    },
    Error {
        path: String,
        name: String,
        error: String,
    },
}

impl FileState {
    pub fn path(&self) -> &str {
        match self {
            Self::Loading { path, .. }
            | Self::Ready { path, .. }
            | Self::Refreshing { path, .. }
            | Self::Missing { path, .. }
            | Self::Error { path, .. } => path,
        }
    }

    pub fn name(&self) -> &str {
        match self {
            Self::Loading { name, .. }
            | Self::Ready { name, .. }
            | Self::Refreshing { name, .. }
            | Self::Missing { name, .. }
            | Self::Error { name, .. } => name,
        }
    }

    pub fn content(&self) -> Option<&FileContent> {
        match self {
            Self::Ready { content, .. } | Self::Refreshing { content, .. } => Some(content),
            _ => None,
        }
    }

    pub fn error(&self) -> Option<&str> {
        match self {
            Self::Missing { error, .. } | Self::Error { error, .. } => Some(error),
            _ => None,
        }
    }

    pub fn is_loading(&self) -> bool {
        matches!(self, Self::Loading { .. } | Self::Refreshing { .. })
    }

    pub fn is_loaded(&self) -> bool {
        matches!(self, Self::Ready { .. } | Self::Refreshing { .. })
    }

    pub fn is_not_found(&self) -> bool {
        matches!(self, Self::Missing { .. })
    }
}

/// 行区间侧标记（diff 视图用）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChangeSide {
    Additions,
    Deletions,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SelectedLineRange {
    pub start: i64,
    pub end: i64,
    pub side: Option<ChangeSide>,
    pub end_side: Option<ChangeSide>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileSelection {
    pub start_line: i64,
    pub start_char: i64,
    pub end_line: i64,
    pub end_char: i64,
}

/// 把选中的行区间（可能反向）规整成起止行。
pub fn selection_from_lines(range: SelectedLineRange) -> FileSelection {
    FileSelection {
        start_line: range.start.min(range.end),
        end_line: range.start.max(range.end),
        start_char: 0,
        end_char: 0,
    }
}
