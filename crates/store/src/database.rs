// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 客户端 SQLite 连接与表结构：所有持久化操作都经这里获取同一个连接。

use std::sync::{Mutex, MutexGuard, OnceLock};

use rusqlite::Connection;

use crate::error::StoreError;
use crate::paths;

/// 客户端数据库表结构；新增表时同样用 `IF NOT EXISTS` 兼容旧库。
const SCHEMA_SQL: &str = "
CREATE TABLE IF NOT EXISTS setting (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL,
    time_created INTEGER NOT NULL,
    time_updated INTEGER NOT NULL
);
";

/// 在客户端数据库上执行一段操作，全部模块共用同一个连接。
pub(crate) fn with_connection<T>(
    action: impl FnOnce(&Connection) -> Result<T, StoreError>,
) -> Result<T, StoreError> {
    let guard = connection()?;
    action(&guard)
}

fn connection() -> Result<MutexGuard<'static, Connection>, StoreError> {
    static CONNECTION: OnceLock<Result<Mutex<Connection>, String>> = OnceLock::new();
    let connection =
        CONNECTION.get_or_init(|| open().map(Mutex::new).map_err(|error| error.to_string()));
    match connection {
        Ok(connection) => Ok(connection
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())),
        Err(message) => Err(StoreError::Unavailable(message.clone())),
    }
}

fn open() -> Result<Connection, StoreError> {
    let path = paths::database_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|source| StoreError::Directory {
            path: parent.to_path_buf(),
            source,
        })?;
    }
    let connection = Connection::open(path)?;
    configure(&connection)?;
    connection.execute_batch(SCHEMA_SQL)?;
    Ok(connection)
}

fn configure(connection: &Connection) -> Result<(), StoreError> {
    let _: String = connection.query_row("PRAGMA journal_mode = WAL", [], |row| row.get(0))?;
    connection.execute_batch(
        "PRAGMA synchronous = NORMAL;
         PRAGMA busy_timeout = 5000;
         PRAGMA foreign_keys = ON;",
    )?;
    Ok(())
}
