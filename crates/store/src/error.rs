// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 客户端本地存储错误。

use std::path::PathBuf;

/// 打开或读写客户端数据库时的错误。
#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("创建数据库目录 {path} 失败：{source}")]
    Directory {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("SQLite 错误：{0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("{0}")]
    Unavailable(String),
}
