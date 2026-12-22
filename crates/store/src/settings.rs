// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 应用设置的读写：在客户端数据库的 `setting` 表中按 key 保存 JSON 文档。

use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{OptionalExtension, params};

use crate::database;
use crate::error::StoreError;

/// 读取设置文档；键不存在时返回 `None`。
pub fn get(key: &str) -> Result<Option<String>, StoreError> {
    database::with_connection(|connection| {
        connection
            .query_row(
                "SELECT value FROM setting WHERE key = ?1",
                params![key],
                |row| row.get(0),
            )
            .optional()
            .map_err(StoreError::from)
    })
}

/// 写入或覆盖设置文档，保留首次创建的 `time_created`。
pub fn set(key: &str, value: &str) -> Result<(), StoreError> {
    let now = now_millis();
    database::with_connection(|connection| {
        connection
            .execute(
                "INSERT INTO setting (key, value, time_created, time_updated)
                 VALUES (?1, ?2, ?3, ?3)
                 ON CONFLICT(key) DO UPDATE SET
                     value = excluded.value,
                     time_updated = excluded.time_updated",
                params![key, value, now],
            )
            .map_err(StoreError::from)?;
        Ok(())
    })
}

fn now_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as i64)
        .unwrap_or_default()
}
