// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! SQLite 存储：完整 41 表 schema、版本化 migration、会话/消息/part、
//! inbox、turn diff、KV 与 durable event。
//!
//! 数据库文件结构与 TS `schema.gen.ts` 对齐；会话行另存的多余列在更新时保留原值，
//! 消息的 `parts` 落到 `session_part` 表，`session_message.data` 记录角色与创建时间。

#![allow(dead_code)]

use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use std::sync::{Mutex, MutexGuard};

use protocol::account::{AccountInfo, AccountState};
use protocol::credential::CredentialValue;
use protocol::id::{CredentialId, MessageId, SessionId};
use protocol::message::{
    ContentPart, Message, MessageOrder, Role, SessionMessagesQuery, SessionMessagesResponse,
};
use protocol::model::TokenUsage;
use protocol::session::{SessionInfo, SessionStats};
use rusqlite::{Connection, OptionalExtension, Statement, Transaction, params};

use super::schema::{MIGRATION_IDS, MIGRATION_TABLE, SCHEMA_SQL};
use super::{
    BASELINE_PROJECT_ID, CredentialRecord, QueueEntry, SavedPermission, SessionStore, StoredEvent,
    TurnDiff,
};
use crate::clock::now_millis;
use crate::error::KernelError;
use crate::ids;
use crate::session::{MessagePagePlan, Session};

const BASELINE_PROJECT_WORKTREE: &str = "/";
const SESSION_DIRECTORY: &str = "/";
const SESSION_VERSION: &str = env!("CARGO_PKG_VERSION");

/// SQLite 存储；单连接加互斥锁即可满足 `Send + Sync`。
pub(crate) struct SqliteStore {
    connection: Mutex<Connection>,
}

impl SqliteStore {
    /// 打开文件数据库并确保表结构存在，父目录缺失时先创建。
    pub(crate) fn open(path: impl AsRef<Path>) -> Result<Self, KernelError> {
        let path = path.as_ref();
        if let Some(parent) = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            std::fs::create_dir_all(parent).map_err(|error| {
                KernelError::Storage(format!(
                    "create database directory {}: {error}",
                    parent.display()
                ))
            })?;
        }
        Self::connect(path)
    }

    /// 测试用的内存数据库。
    pub(crate) fn in_memory() -> Result<Self, KernelError> {
        Self::connect(Path::new(":memory:"))
    }

    fn connect(path: &Path) -> Result<Self, KernelError> {
        let mut connection = Connection::open(path).map_err(storage)?;
        configure(&connection)?;
        migrate(&mut connection)?;
        Ok(Self {
            connection: Mutex::new(connection),
        })
    }

    fn lock(&self) -> MutexGuard<'_, Connection> {
        self.connection
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// 读取 KV 值；键不存在时返回 `None`。
    pub(crate) fn kv_get(&self, key: &str) -> Result<Option<String>, KernelError> {
        self.lock()
            .query_row("SELECT value FROM kv WHERE key = ?1", params![key], |row| {
                row.get(0)
            })
            .optional()
            .map_err(storage)
    }

    /// 写入或覆盖 KV 值，保留首次创建的 `time_created`。
    pub(crate) fn kv_set(&self, key: &str, value: &str) -> Result<(), KernelError> {
        let now = now_millis();
        self.lock()
            .execute(
                "INSERT INTO kv (key, value, time_created, time_updated)
                 VALUES (?1, ?2, ?3, ?3)
                 ON CONFLICT(key) DO UPDATE SET
                     value = excluded.value,
                     time_updated = excluded.time_updated",
                params![key, value, now],
            )
            .map_err(storage)?;
        Ok(())
    }

    /// 删除 KV 值，返回是否确实删除了记录。
    pub(crate) fn kv_delete(&self, key: &str) -> Result<bool, KernelError> {
        let deleted = self
            .lock()
            .execute("DELETE FROM kv WHERE key = ?1", params![key])
            .map_err(storage)?;
        Ok(deleted > 0)
    }

    /// 按键前缀读取 KV，结果按 key 升序。
    pub(crate) fn kv_scan(&self, prefix: &str) -> Result<Vec<(String, String)>, KernelError> {
        let connection = self.lock();
        let mut statement = connection
            .prepare(
                "SELECT key, value FROM kv
                 WHERE substr(key, 1, length(?1)) = ?1
                 ORDER BY key",
            )
            .map_err(storage)?;
        let rows = statement
            .query_map(params![prefix], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })
            .map_err(storage)?;
        rows.collect::<rusqlite::Result<Vec<_>>>().map_err(storage)
    }

    /// 为聚合追加一条 durable event，自动分配聚合内单调递增的 `seq`。
    pub(crate) fn append_event(
        &self,
        aggregate_id: &str,
        event_type: &str,
        data: &str,
    ) -> Result<StoredEvent, KernelError> {
        let mut connection = self.lock();
        let transaction = connection.transaction().map_err(storage)?;
        transaction
            .execute(
                "INSERT OR IGNORE INTO event_sequence (aggregate_id, seq) VALUES (?1, 0)",
                params![aggregate_id],
            )
            .map_err(storage)?;
        transaction
            .execute(
                "UPDATE event_sequence SET seq = seq + 1 WHERE aggregate_id = ?1",
                params![aggregate_id],
            )
            .map_err(storage)?;
        let seq: i64 = transaction
            .query_row(
                "SELECT seq FROM event_sequence WHERE aggregate_id = ?1",
                params![aggregate_id],
                |row| row.get(0),
            )
            .map_err(storage)?;
        let id = ids::event_id();
        let created = now_millis();
        transaction
            .execute(
                "INSERT INTO event (id, aggregate_id, seq, created, type, data)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![id, aggregate_id, seq, created, event_type, data],
            )
            .map_err(storage)?;
        transaction.commit().map_err(storage)?;
        Ok(StoredEvent {
            id,
            aggregate_id: aggregate_id.to_owned(),
            seq,
            created,
            event_type: event_type.to_owned(),
            data: data.to_owned(),
        })
    }

    /// 按聚合读取 `seq > after_seq` 的事件，按序列升序返回。
    pub(crate) fn load_events(
        &self,
        aggregate_id: &str,
        after_seq: i64,
    ) -> Result<Vec<StoredEvent>, KernelError> {
        let connection = self.lock();
        let mut statement = connection
            .prepare(
                "SELECT id, aggregate_id, seq, created, type, data
                 FROM event
                 WHERE aggregate_id = ?1 AND seq > ?2
                 ORDER BY seq ASC",
            )
            .map_err(storage)?;
        let rows = statement
            .query_map(params![aggregate_id, after_seq], |row| {
                Ok(StoredEvent {
                    id: row.get(0)?,
                    aggregate_id: row.get(1)?,
                    seq: row.get(2)?,
                    created: row.get(3)?,
                    event_type: row.get(4)?,
                    data: row.get(5)?,
                })
            })
            .map_err(storage)?;
        rows.collect::<rusqlite::Result<Vec<_>>>().map_err(storage)
    }

    /// 向会话输入队列追加条目，`enqueued_seq` 在会话内递增。
    pub(crate) fn queue_enqueue(
        &self,
        session_id: &SessionId,
        kind: &str,
        payload: &str,
        delivery: &str,
    ) -> Result<QueueEntry, KernelError> {
        let mut connection = self.lock();
        let transaction = connection.transaction().map_err(storage)?;
        let enqueued_seq: i64 = transaction
            .query_row(
                "SELECT COALESCE(MAX(enqueued_seq), 0) + 1
                 FROM session_inbox
                 WHERE session_id = ?1",
                params![session_id.as_str()],
                |row| row.get(0),
            )
            .map_err(storage)?;
        let id = ids::message_id();
        let time_created = now_millis();
        transaction
            .execute(
                "INSERT INTO session_inbox
                    (id, session_id, type, payload, delivery, enqueued_seq, time_created)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    id.as_str(),
                    session_id.as_str(),
                    kind,
                    payload,
                    delivery,
                    enqueued_seq,
                    time_created
                ],
            )
            .map_err(storage)?;
        transaction.commit().map_err(storage)?;
        Ok(QueueEntry {
            id,
            session_id: session_id.clone(),
            kind: kind.to_owned(),
            payload: payload.to_owned(),
            delivery: delivery.to_owned(),
            enqueued_seq,
            time_created,
        })
    }

    /// 读取会话输入队列，按入队顺序返回。
    pub(crate) fn queue_list(
        &self,
        session_id: &SessionId,
    ) -> Result<Vec<QueueEntry>, KernelError> {
        let connection = self.lock();
        let mut statement = connection
            .prepare(
                "SELECT id, session_id, type, payload, delivery, enqueued_seq, time_created
                 FROM session_inbox
                 WHERE session_id = ?1
                 ORDER BY enqueued_seq ASC",
            )
            .map_err(storage)?;
        let rows = statement
            .query_map(params![session_id.as_str()], |row| {
                Ok(QueueEntry {
                    id: MessageId::new(row.get::<_, String>(0)?),
                    session_id: SessionId::new(row.get::<_, String>(1)?),
                    kind: row.get(2)?,
                    payload: row.get(3)?,
                    delivery: row.get(4)?,
                    enqueued_seq: row.get(5)?,
                    time_created: row.get(6)?,
                })
            })
            .map_err(storage)?;
        rows.collect::<rusqlite::Result<Vec<_>>>().map_err(storage)
    }

    /// 删除输入队列条目，返回是否确实删除了记录。
    pub(crate) fn queue_remove(&self, id: &MessageId) -> Result<bool, KernelError> {
        let deleted = self
            .lock()
            .execute(
                "DELETE FROM session_inbox WHERE id = ?1",
                params![id.as_str()],
            )
            .map_err(storage)?;
        Ok(deleted > 0)
    }

    /// 保存（或覆盖）某个回合的 diff 数据，保留首次创建的 `time_created`。
    pub(crate) fn put_turn_diff(
        &self,
        session_id: &SessionId,
        from_message_id: &MessageId,
        data: &str,
    ) -> Result<(), KernelError> {
        let now = now_millis();
        self.lock()
            .execute(
                "INSERT INTO session_turn_diff
                    (session_id, from_message_id, time_created, time_updated, data)
                 VALUES (?1, ?2, ?3, ?3, ?4)
                 ON CONFLICT(session_id, from_message_id) DO UPDATE SET
                     time_updated = excluded.time_updated,
                     data = excluded.data",
                params![session_id.as_str(), from_message_id.as_str(), now, data],
            )
            .map_err(storage)?;
        Ok(())
    }

    /// 读取某个回合的 diff。
    pub(crate) fn get_turn_diff(
        &self,
        session_id: &SessionId,
        from_message_id: &MessageId,
    ) -> Result<Option<TurnDiff>, KernelError> {
        self.lock()
            .query_row(
                "SELECT session_id, from_message_id, data, time_created, time_updated
                 FROM session_turn_diff
                 WHERE session_id = ?1 AND from_message_id = ?2",
                params![session_id.as_str(), from_message_id.as_str()],
                |row| {
                    Ok(TurnDiff {
                        session_id: SessionId::new(row.get::<_, String>(0)?),
                        from_message_id: MessageId::new(row.get::<_, String>(1)?),
                        data: row.get(2)?,
                        time_created: row.get(3)?,
                        time_updated: row.get(4)?,
                    })
                },
            )
            .optional()
            .map_err(storage)
    }
}

impl SessionStore for SqliteStore {
    fn kv_get(&self, key: &str) -> Result<Option<String>, KernelError> {
        SqliteStore::kv_get(self, key)
    }

    fn kv_set(&self, key: &str, value: &str) -> Result<(), KernelError> {
        SqliteStore::kv_set(self, key, value)
    }

    fn kv_delete(&self, key: &str) -> Result<bool, KernelError> {
        SqliteStore::kv_delete(self, key)
    }

    fn kv_scan(&self, prefix: &str) -> Result<Vec<(String, String)>, KernelError> {
        SqliteStore::kv_scan(self, prefix)
    }

    fn list(&self) -> Result<Vec<SessionInfo>, KernelError> {
        let connection = self.lock();
        let mut statement = connection
            .prepare(
                "SELECT id, title, time_created, time_updated, time_archived,
                 tokens_input, tokens_output, tokens_reasoning,
                 tokens_cache_read, tokens_cache_write,
                 stat_turns, stat_steps, stat_model_time, stat_tool_time,
                 stat_output_tokens, stat_context_tokens
                 FROM session
                 WHERE time_trashed IS NULL
                 ORDER BY time_updated DESC, id DESC",
            )
            .map_err(storage)?;
        let rows = statement.query_map([], read_session_row).map_err(storage)?;
        rows.collect::<rusqlite::Result<Vec<_>>>().map_err(storage)
    }

    fn load(&self, id: &SessionId) -> Result<Option<Session>, KernelError> {
        let connection = self.lock();
        let mut session = connection
            .query_row(
                "SELECT id, title, time_created, time_updated,
                 tokens_input, tokens_output, tokens_reasoning,
                 tokens_cache_read, tokens_cache_write,
                 stat_turns, stat_steps, stat_model_time, stat_tool_time,
                 stat_output_tokens, stat_context_tokens,
                        agent, model, prompt, metadata, permission,
                        time_pinned, time_archived
                 FROM session
                 WHERE id = ?1",
                params![id.as_str()],
                read_session,
            )
            .optional()
            .map_err(storage)?;
        let Some(session) = session.as_mut() else {
            return Ok(None);
        };
        session.messages = read_messages(&connection, id)?;
        Ok(Some(session.clone()))
    }

    fn load_info(&self, id: &SessionId) -> Result<Option<SessionInfo>, KernelError> {
        self.lock()
            .query_row(
                "SELECT id, title, time_created, time_updated, time_archived,
                 tokens_input, tokens_output, tokens_reasoning,
                 tokens_cache_read, tokens_cache_write,
                 stat_turns, stat_steps, stat_model_time, stat_tool_time,
                 stat_output_tokens, stat_context_tokens
                 FROM session
                 WHERE id = ?1",
                params![id.as_str()],
                read_session_row,
            )
            .optional()
            .map_err(storage)
    }

    fn message_page(
        &self,
        session_id: &SessionId,
        query: &SessionMessagesQuery,
    ) -> Result<Option<SessionMessagesResponse>, KernelError> {
        let plan = MessagePagePlan::new(query)?;
        let connection = self.lock();
        let exists: bool = connection
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM session WHERE id = ?1)",
                params![session_id.as_str()],
                |row| row.get(0),
            )
            .map_err(storage)?;
        if !exists {
            return Ok(None);
        }
        let anchor_seq = match &plan.anchor_id {
            Some(id) => connection
                .query_row(
                    "SELECT seq FROM session_message
                     WHERE session_id = ?1 AND id = ?2",
                    params![session_id.as_str(), id],
                    |row| row.get::<_, i64>(0),
                )
                .optional()
                .map_err(storage)?,
            None => None,
        };
        if plan.anchor_id.is_some() && anchor_seq.is_none() {
            return Ok(Some(SessionMessagesResponse::default()));
        }
        let (rows, mut parts_statement) =
            query_message_page(&connection, session_id, &plan, anchor_seq)?;
        let mut messages = Vec::with_capacity(rows.len());
        for (id, role, created_at, data) in rows {
            let parts = read_message_parts(&mut parts_statement, &id)?;
            messages.push(Message {
                id: MessageId::new(id),
                role: decode_role(&role)?,
                parts,
                created_at,
                metadata: read_message_metadata(&data)?,
            });
        }
        Ok(Some(plan.finish(messages)))
    }

    fn save(&self, session: &Session) -> Result<(), KernelError> {
        let mut connection = self.lock();
        let transaction = connection.transaction().map_err(storage)?;
        save_session(&transaction, session)?;
        replace_message_rows(&transaction, &session.info.id, &session.messages)?;
        transaction.commit().map_err(storage)
    }

    fn save_meta(&self, session: &Session) -> Result<(), KernelError> {
        let mut connection = self.lock();
        let transaction = connection.transaction().map_err(storage)?;
        save_session(&transaction, session)?;
        transaction.commit().map_err(storage)
    }

    fn append_message(&self, session_id: &SessionId, message: &Message) -> Result<(), KernelError> {
        let mut connection = self.lock();
        let transaction = connection.transaction().map_err(storage)?;
        let next_seq: i64 = transaction
            .query_row(
                "SELECT COALESCE(MAX(seq), -1) + 1
                 FROM session_message
                 WHERE session_id = ?1",
                params![session_id.as_str()],
                |row| row.get(0),
            )
            .map_err(storage)?;
        insert_message(&transaction, session_id, message, next_seq)?;
        transaction
            .execute(
                "UPDATE session SET time_updated = ?1 WHERE id = ?2",
                params![now_millis(), session_id.as_str()],
            )
            .map_err(storage)?;
        transaction.commit().map_err(storage)
    }

    fn replace_messages(
        &self,
        session_id: &SessionId,
        messages: &[Message],
        updated_at: i64,
    ) -> Result<(), KernelError> {
        let mut connection = self.lock();
        let transaction = connection.transaction().map_err(storage)?;
        let updated = transaction
            .execute(
                "UPDATE session SET time_updated = ?1 WHERE id = ?2",
                params![updated_at, session_id.as_str()],
            )
            .map_err(storage)?;
        if updated == 0 {
            return Err(KernelError::SessionNotFound(session_id.clone()));
        }
        replace_message_rows(&transaction, session_id, messages)?;
        transaction.commit().map_err(storage)
    }

    fn append_event(
        &self,
        aggregate_id: &str,
        event_type: &str,
        data: &str,
    ) -> Result<StoredEvent, KernelError> {
        SqliteStore::append_event(self, aggregate_id, event_type, data)
    }

    fn load_events(
        &self,
        aggregate_id: &str,
        after_seq: i64,
    ) -> Result<Vec<StoredEvent>, KernelError> {
        SqliteStore::load_events(self, aggregate_id, after_seq)
    }

    fn queue_enqueue(
        &self,
        session_id: &SessionId,
        kind: &str,
        payload: &str,
        delivery: &str,
    ) -> Result<QueueEntry, KernelError> {
        SqliteStore::queue_enqueue(self, session_id, kind, payload, delivery)
    }

    fn queue_list(&self, session_id: &SessionId) -> Result<Vec<QueueEntry>, KernelError> {
        SqliteStore::queue_list(self, session_id)
    }

    fn queue_remove(&self, id: &MessageId) -> Result<bool, KernelError> {
        SqliteStore::queue_remove(self, id)
    }

    fn queue_update_delivery(&self, id: &MessageId, delivery: &str) -> Result<bool, KernelError> {
        let updated = self
            .lock()
            .execute(
                "UPDATE session_inbox SET delivery = ?1 WHERE id = ?2",
                params![delivery, id.as_str()],
            )
            .map_err(storage)?;
        Ok(updated > 0)
    }

    fn put_turn_diff(
        &self,
        session_id: &SessionId,
        from_message_id: &MessageId,
        data: &str,
    ) -> Result<(), KernelError> {
        SqliteStore::put_turn_diff(self, session_id, from_message_id, data)
    }

    fn turn_diffs(&self, session_id: &SessionId) -> Result<Vec<TurnDiff>, KernelError> {
        let connection = self.lock();
        let mut statement = connection
            .prepare(
                "SELECT session_id, from_message_id, data, time_created, time_updated
                 FROM session_turn_diff
                 WHERE session_id = ?1
                 ORDER BY time_created ASC, from_message_id ASC",
            )
            .map_err(storage)?;
        let rows = statement
            .query_map(params![session_id.as_str()], |row| {
                Ok(TurnDiff {
                    session_id: SessionId::new(row.get::<_, String>(0)?),
                    from_message_id: MessageId::new(row.get::<_, String>(1)?),
                    data: row.get(2)?,
                    time_created: row.get(3)?,
                    time_updated: row.get(4)?,
                })
            })
            .map_err(storage)?;
        rows.collect::<rusqlite::Result<Vec<_>>>().map_err(storage)
    }

    fn get_turn_diff(
        &self,
        session_id: &SessionId,
        from_message_id: &MessageId,
    ) -> Result<Option<TurnDiff>, KernelError> {
        SqliteStore::get_turn_diff(self, session_id, from_message_id)
    }

    fn permission_saved_list(
        &self,
        project_id: Option<&str>,
    ) -> Result<Vec<SavedPermission>, KernelError> {
        let connection = self.lock();
        let mut statement = connection
            .prepare(
                "SELECT id, project_id, action, resource, time_created, time_updated
                 FROM permission
                 WHERE (?1 IS NULL OR project_id = ?1)
                 ORDER BY time_created ASC, id ASC",
            )
            .map_err(storage)?;
        let rows = statement
            .query_map(params![project_id], read_saved_permission_row)
            .map_err(storage)?;
        rows.collect::<rusqlite::Result<Vec<_>>>().map_err(storage)
    }

    fn permission_saved_add(
        &self,
        project_id: &str,
        action: &str,
        resources: &[String],
    ) -> Result<(), KernelError> {
        let connection = self.lock();
        let now = now_millis();
        let mut statement = connection
            .prepare(
                "INSERT OR IGNORE INTO permission
                    (id, project_id, action, resource, time_created, time_updated)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
            )
            .map_err(storage)?;
        for resource in resources {
            statement
                .execute(params![
                    ids::permission_saved_id(),
                    project_id,
                    action,
                    resource,
                    now
                ])
                .map_err(storage)?;
        }
        Ok(())
    }

    fn permission_saved_update(
        &self,
        id: &str,
        action: Option<&str>,
        resource: Option<&str>,
    ) -> Result<SavedPermission, KernelError> {
        let connection = self.lock();
        let current = connection
            .query_row(
                "SELECT id, project_id, action, resource, time_created, time_updated
                 FROM permission
                 WHERE id = ?1",
                params![id],
                read_saved_permission_row,
            )
            .optional()
            .map_err(storage)?;
        let Some(current) = current else {
            return Err(KernelError::PermissionSavedNotFound(id.to_owned()));
        };
        let action = action.unwrap_or(&current.action).to_owned();
        let resource = resource.unwrap_or(&current.resource).to_owned();
        let now = now_millis();
        let updated = connection.execute(
            "UPDATE permission SET action = ?1, resource = ?2, time_updated = ?3
             WHERE id = ?4",
            params![action, resource, now, id],
        );
        if let Err(error) = updated {
            if is_unique_violation(&error) {
                return Err(KernelError::PermissionSavedConflict { action, resource });
            }
            return Err(storage(error));
        }
        Ok(SavedPermission {
            action,
            resource,
            updated_at: now,
            ..current
        })
    }

    fn permission_saved_remove(&self, id: &str) -> Result<bool, KernelError> {
        let removed = self
            .lock()
            .execute("DELETE FROM permission WHERE id = ?1", params![id])
            .map_err(storage)?;
        Ok(removed > 0)
    }

    fn credentials(&self) -> Result<Vec<CredentialRecord>, KernelError> {
        let connection = self.lock();
        let mut statement = connection
            .prepare(
                "SELECT id, integration_id, label, value, active, time_created, time_updated
                 FROM credential
                 WHERE integration_id IS NOT NULL
                 ORDER BY time_created ASC, id ASC",
            )
            .map_err(storage)?;
        let rows = statement
            .query_map([], read_credential_row)
            .map_err(storage)?;
        let mut credentials = Vec::new();
        for row in rows {
            if let Some(record) = decode_credential(row.map_err(storage)?)? {
                credentials.push(record);
            }
        }
        Ok(credentials)
    }

    fn credential(&self, id: &CredentialId) -> Result<Option<CredentialRecord>, KernelError> {
        let connection = self.lock();
        let row = connection
            .query_row(
                "SELECT id, integration_id, label, value, active, time_created, time_updated
                 FROM credential
                 WHERE id = ?1 AND integration_id IS NOT NULL",
                params![id.as_str()],
                read_credential_row,
            )
            .optional()
            .map_err(storage)?;
        match row {
            Some(row) => decode_credential(row),
            None => Ok(None),
        }
    }

    fn credential_current(
        &self,
        integration_id: &str,
    ) -> Result<Option<CredentialRecord>, KernelError> {
        let connection = self.lock();
        let row = connection
            .query_row(
                "SELECT id, integration_id, label, value, active, time_created, time_updated
                 FROM credential
                 WHERE integration_id = ?1
                 ORDER BY active DESC, time_created DESC, id DESC
                 LIMIT 1",
                params![integration_id],
                read_credential_row,
            )
            .optional()
            .map_err(storage)?;
        match row {
            Some(row) => decode_credential(row),
            None => Ok(None),
        }
    }

    fn insert_credential(&self, record: &CredentialRecord) -> Result<(), KernelError> {
        self.lock()
            .execute(
                "INSERT INTO credential
                    (id, integration_id, label, value, active, time_created, time_updated)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    record.id.as_str(),
                    record.integration_id,
                    record.label,
                    serde_json::to_string(&record.value).map_err(storage)?,
                    i64::from(record.active),
                    record.time_created,
                    record.time_updated
                ],
            )
            .map_err(storage)?;
        Ok(())
    }

    fn update_credential(
        &self,
        id: &CredentialId,
        label: Option<&str>,
        value: Option<&CredentialValue>,
    ) -> Result<(), KernelError> {
        if label.is_none() && value.is_none() {
            return Ok(());
        }
        let encoded = match value {
            Some(value) => Some(serde_json::to_string(value).map_err(storage)?),
            None => None,
        };
        self.lock()
            .execute(
                "UPDATE credential
                 SET label = COALESCE(?1, label),
                     value = COALESCE(?2, value),
                     time_updated = ?3
                 WHERE id = ?4",
                params![label, encoded, now_millis(), id.as_str()],
            )
            .map_err(storage)?;
        Ok(())
    }

    fn delete_credential(&self, id: &CredentialId) -> Result<bool, KernelError> {
        let deleted = self
            .lock()
            .execute("DELETE FROM credential WHERE id = ?1", params![id.as_str()])
            .map_err(storage)?;
        Ok(deleted > 0)
    }

    fn set_credential_active(
        &self,
        id: &CredentialId,
        active: bool,
        now: i64,
    ) -> Result<(), KernelError> {
        self.lock()
            .execute(
                "UPDATE credential SET active = ?1, time_updated = ?2 WHERE id = ?3",
                params![i64::from(active), now, id.as_str()],
            )
            .map_err(storage)?;
        Ok(())
    }

    fn deactivate_credentials(&self, integration_id: &str, now: i64) -> Result<(), KernelError> {
        self.lock()
            .execute(
                "UPDATE credential SET active = 0, time_updated = ?2
                 WHERE integration_id = ?1",
                params![integration_id, now],
            )
            .map_err(storage)?;
        Ok(())
    }

    fn accounts(&self) -> Result<Vec<AccountInfo>, KernelError> {
        let connection = self.lock();
        let mut statement = connection
            .prepare(
                "SELECT id, email, url, access_token, refresh_token, token_expiry,
                        time_created, time_updated
                 FROM account
                 ORDER BY time_created ASC, id ASC",
            )
            .map_err(storage)?;
        let rows = statement.query_map([], read_account_row).map_err(storage)?;
        rows.collect::<rusqlite::Result<Vec<_>>>().map_err(storage)
    }

    fn account(&self, id: &str) -> Result<Option<AccountInfo>, KernelError> {
        self.lock()
            .query_row(
                "SELECT id, email, url, access_token, refresh_token, token_expiry,
                        time_created, time_updated
                 FROM account
                 WHERE id = ?1",
                params![id],
                read_account_row,
            )
            .optional()
            .map_err(storage)
    }

    fn save_account(&self, account: &AccountInfo) -> Result<(), KernelError> {
        self.lock()
            .execute(
                "INSERT INTO account
                    (id, email, url, access_token, refresh_token, token_expiry,
                     time_created, time_updated)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                 ON CONFLICT(id) DO UPDATE SET
                     email = excluded.email,
                     url = excluded.url,
                     access_token = excluded.access_token,
                     refresh_token = excluded.refresh_token,
                     token_expiry = excluded.token_expiry,
                     time_updated = excluded.time_updated",
                params![
                    account.id,
                    account.email,
                    account.url,
                    account.access_token,
                    account.refresh_token,
                    account.token_expiry,
                    account.time_created,
                    account.time_updated
                ],
            )
            .map_err(storage)?;
        Ok(())
    }

    fn delete_account(&self, id: &str) -> Result<bool, KernelError> {
        let deleted = self
            .lock()
            .execute("DELETE FROM account WHERE id = ?1", params![id])
            .map_err(storage)?;
        Ok(deleted > 0)
    }

    fn account_state(&self) -> Result<AccountState, KernelError> {
        self.lock()
            .query_row(
                "SELECT active_account_id, active_org_id FROM account_state WHERE id = 1",
                [],
                |row| {
                    Ok(AccountState {
                        active_account_id: row.get(0)?,
                        active_org_id: row.get(1)?,
                    })
                },
            )
            .optional()
            .map(Option::unwrap_or_default)
            .map_err(storage)
    }

    fn save_account_state(&self, state: &AccountState) -> Result<(), KernelError> {
        self.lock()
            .execute(
                "INSERT INTO account_state (id, active_account_id, active_org_id)
                 VALUES (1, ?1, ?2)
                 ON CONFLICT(id) DO UPDATE SET
                     active_account_id = excluded.active_account_id,
                     active_org_id = excluded.active_org_id",
                params![state.active_account_id, state.active_org_id],
            )
            .map_err(storage)?;
        Ok(())
    }
}

fn read_credential_row(
    row: &rusqlite::Row<'_>,
) -> rusqlite::Result<(
    String,
    Option<String>,
    String,
    String,
    Option<i64>,
    i64,
    i64,
)> {
    Ok((
        row.get(0)?,
        row.get(1)?,
        row.get(2)?,
        row.get(3)?,
        row.get(4)?,
        row.get(5)?,
        row.get(6)?,
    ))
}

fn decode_credential(
    row: (
        String,
        Option<String>,
        String,
        String,
        Option<i64>,
        i64,
        i64,
    ),
) -> Result<Option<CredentialRecord>, KernelError> {
    let (id, integration_id, label, value, active, time_created, time_updated) = row;
    let Some(integration_id) = integration_id else {
        return Ok(None);
    };
    let value: CredentialValue = serde_json::from_str(&value).map_err(storage)?;
    Ok(Some(CredentialRecord {
        id: CredentialId::new(id),
        integration_id,
        label,
        value,
        active: active.unwrap_or(0) != 0,
        time_created,
        time_updated,
    }))
}

fn read_account_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<AccountInfo> {
    Ok(AccountInfo {
        id: row.get(0)?,
        email: row.get(1)?,
        url: row.get(2)?,
        access_token: row.get(3)?,
        refresh_token: row.get(4)?,
        token_expiry: row.get(5)?,
        time_created: row.get(6)?,
        time_updated: row.get(7)?,
    })
}

fn configure(connection: &Connection) -> Result<(), KernelError> {
    let _: String = connection
        .query_row("PRAGMA journal_mode = WAL", [], |row| row.get(0))
        .map_err(storage)?;
    connection
        .execute_batch(
            "PRAGMA synchronous = NORMAL;
             PRAGMA busy_timeout = 5000;
             PRAGMA foreign_keys = ON;",
        )
        .map_err(storage)
}

/// 按库文件现状选择：空库建最终结构、早期简化库升级、已有 TS/自身库校验迁移。
fn migrate(connection: &mut Connection) -> Result<(), KernelError> {
    let owned = owned_tables(connection)?;
    if owned.is_empty() {
        bootstrap(connection)?;
        return ensure_baseline_project(connection);
    }
    if table_exists(connection, "session")? && !column_exists(connection, "session", "project_id")?
    {
        upgrade_legacy(connection)?;
        return ensure_baseline_project(connection);
    }
    if !table_exists(connection, "migration")? {
        if table_exists(connection, "__drizzle_migrations")? {
            seed_from_drizzle(connection)?;
        } else {
            return Err(KernelError::Storage(
                "database is not empty and has no migration history".to_owned(),
            ));
        }
    }
    ensure_migrations_applied(connection)?;
    ensure_baseline_project(connection)
}

fn owned_tables(connection: &Connection) -> Result<Vec<String>, KernelError> {
    let mut statement = connection
        .prepare(
            "SELECT name FROM sqlite_master
             WHERE type = 'table' AND name NOT LIKE 'sqlite_%'",
        )
        .map_err(storage)?;
    let rows = statement
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(storage)?;
    let mut tables = Vec::new();
    for row in rows {
        let name = row.map_err(storage)?;
        if !name.starts_with('_') {
            tables.push(name);
        }
    }
    Ok(tables)
}

fn table_exists(connection: &Connection, name: &str) -> Result<bool, KernelError> {
    connection
        .query_row(
            "SELECT EXISTS(
                SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1
             )",
            params![name],
            |row| row.get::<_, bool>(0),
        )
        .map_err(storage)
}

fn column_exists(connection: &Connection, table: &str, column: &str) -> Result<bool, KernelError> {
    connection
        .query_row(
            "SELECT EXISTS(
                SELECT 1 FROM pragma_table_info(?1) WHERE name = ?2
             )",
            params![table, column],
            |row| row.get::<_, bool>(0),
        )
        .map_err(storage)
}

fn bootstrap(connection: &mut Connection) -> Result<(), KernelError> {
    let now = now_millis();
    let transaction = connection.transaction().map_err(storage)?;
    transaction.execute_batch(SCHEMA_SQL).map_err(storage)?;
    transaction
        .execute_batch(MIGRATION_TABLE)
        .map_err(storage)?;
    record_migrations(&transaction, now)?;
    insert_baseline_project(&transaction, now)?;
    transaction.commit().map_err(storage)
}

fn record_migrations(transaction: &Transaction<'_>, now: i64) -> Result<(), KernelError> {
    let mut insert = transaction
        .prepare("INSERT OR IGNORE INTO migration (id, time_completed) VALUES (?1, ?2)")
        .map_err(storage)?;
    for id in MIGRATION_IDS {
        insert.execute(params![id, now]).map_err(storage)?;
    }
    Ok(())
}

/// 旧 TS 数据库的 Drizzle journal 迁移记录搬进新的 `migration` 表，避免重放历史 SQL。
fn seed_from_drizzle(connection: &mut Connection) -> Result<(), KernelError> {
    let now = now_millis();
    connection.execute_batch(MIGRATION_TABLE).map_err(storage)?;
    if column_exists(connection, "__drizzle_migrations", "name")? {
        connection
            .execute(
                "INSERT OR IGNORE INTO migration (id, time_completed)
                 SELECT name, ?1 FROM __drizzle_migrations WHERE name IS NOT NULL",
                params![now],
            )
            .map_err(storage)?;
        return Ok(());
    }
    let mut statement = connection
        .prepare(
            "SELECT created_at, strftime('%Y%m%d%H%M%S', created_at / 1000, 'unixepoch')
             FROM __drizzle_migrations
             WHERE created_at IS NOT NULL",
        )
        .map_err(storage)?;
    let rows = statement
        .query_map([], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(storage)?;
    let mut entries = Vec::new();
    for row in rows {
        entries.push(row.map_err(storage)?);
    }
    drop(statement);
    for (created_at, prefix) in entries {
        let migration = MIGRATION_IDS
            .iter()
            .find(|id| id.starts_with(&format!("{prefix}_")))
            .ok_or_else(|| {
                KernelError::Storage(format!(
                    "legacy migration timestamp {created_at} does not match any known migration"
                ))
            })?;
        connection
            .execute(
                "INSERT OR IGNORE INTO migration (id, time_completed) VALUES (?1, ?2)",
                params![migration, now],
            )
            .map_err(storage)?;
    }
    Ok(())
}

fn ensure_migrations_applied(connection: &Connection) -> Result<(), KernelError> {
    let mut statement = connection
        .prepare("SELECT id FROM migration")
        .map_err(storage)?;
    let rows = statement
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(storage)?;
    let mut applied = HashSet::new();
    for row in rows {
        applied.insert(row.map_err(storage)?);
    }
    let missing: Vec<&str> = MIGRATION_IDS
        .iter()
        .copied()
        .filter(|id| !applied.contains(*id))
        .collect();
    if !missing.is_empty() {
        return Err(KernelError::Storage(format!(
            "database is missing migrations (run the TypeScript migration first): {}",
            missing.join(", ")
        )));
    }
    Ok(())
}

struct LegacySession {
    id: String,
    title: Option<String>,
    created_at: i64,
    updated_at: i64,
}

struct LegacyMessage {
    id: String,
    session_id: String,
    role: String,
    seq: i64,
    created_at: i64,
    parts: String,
}

/// 升级早期简化版 `session`/`session_message` 库到完整结构，保留原有会话与消息。
fn upgrade_legacy(connection: &mut Connection) -> Result<(), KernelError> {
    let sessions = read_legacy_sessions(connection)?;
    let messages = read_legacy_messages(connection)?;
    let now = now_millis();
    connection
        .execute_batch("PRAGMA foreign_keys = OFF;")
        .map_err(storage)?;
    let rebuilt = rebuild_legacy(connection, &sessions, &messages, now);
    let restored = connection
        .execute_batch("PRAGMA foreign_keys = ON;")
        .map_err(storage);
    rebuilt?;
    restored
}

fn read_legacy_sessions(connection: &Connection) -> Result<Vec<LegacySession>, KernelError> {
    let mut statement = connection
        .prepare("SELECT id, title, created_at, updated_at FROM session")
        .map_err(storage)?;
    let rows = statement
        .query_map([], |row| {
            Ok(LegacySession {
                id: row.get(0)?,
                title: row.get(1)?,
                created_at: row.get(2)?,
                updated_at: row.get(3)?,
            })
        })
        .map_err(storage)?;
    rows.collect::<rusqlite::Result<Vec<_>>>().map_err(storage)
}

fn read_legacy_messages(connection: &Connection) -> Result<Vec<LegacyMessage>, KernelError> {
    if !table_exists(connection, "session_message")? {
        return Ok(Vec::new());
    }
    let mut statement = connection
        .prepare(
            "SELECT id, session_id, role, seq, created_at, parts
             FROM session_message
             ORDER BY session_id ASC, seq ASC",
        )
        .map_err(storage)?;
    let rows = statement
        .query_map([], |row| {
            Ok(LegacyMessage {
                id: row.get(0)?,
                session_id: row.get(1)?,
                role: row.get(2)?,
                seq: row.get(3)?,
                created_at: row.get(4)?,
                parts: row.get(5)?,
            })
        })
        .map_err(storage)?;
    rows.collect::<rusqlite::Result<Vec<_>>>().map_err(storage)
}

fn rebuild_legacy(
    connection: &mut Connection,
    sessions: &[LegacySession],
    messages: &[LegacyMessage],
    now: i64,
) -> Result<(), KernelError> {
    let transaction = connection.transaction().map_err(storage)?;
    for table in ["session", "session_message"] {
        if table_exists(&transaction, table)? {
            transaction
                .execute_batch(&format!(
                    "ALTER TABLE \"{table}\" RENAME TO \"{table}_legacy\""
                ))
                .map_err(storage)?;
        }
    }
    transaction.execute_batch(SCHEMA_SQL).map_err(storage)?;
    transaction
        .execute_batch(MIGRATION_TABLE)
        .map_err(storage)?;
    record_migrations(&transaction, now)?;
    insert_baseline_project(&transaction, now)?;
    {
        let mut insert_session = transaction
            .prepare(
                "INSERT INTO session
                    (id, project_id, slug, directory, title, version, time_created, time_updated)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            )
            .map_err(storage)?;
        for session in sessions {
            insert_session
                .execute(params![
                    session.id,
                    BASELINE_PROJECT_ID,
                    session.id,
                    SESSION_DIRECTORY,
                    session.title,
                    SESSION_VERSION,
                    session.created_at,
                    session.updated_at
                ])
                .map_err(storage)?;
        }
    }
    {
        let mut insert_message = transaction
            .prepare(
                "INSERT INTO session_message
                    (id, session_id, type, seq, time_created, time_updated, data)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?5, ?6)",
            )
            .map_err(storage)?;
        let mut insert_part = transaction
            .prepare(
                "INSERT INTO session_part
                    (message_id, session_id, ordinal, type, call_id,
                     time_created, time_updated, data)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6, ?7)",
            )
            .map_err(storage)?;
        for message in messages {
            let data = serde_json::json!({
                "id": message.id,
                "type": message.role,
                "time": { "created": message.created_at },
            })
            .to_string();
            insert_message
                .execute(params![
                    message.id,
                    message.session_id,
                    message.role,
                    message.seq,
                    message.created_at,
                    data
                ])
                .map_err(storage)?;
            let parts: Vec<ContentPart> = serde_json::from_str(&message.parts).map_err(storage)?;
            for (ordinal, part) in parts.iter().enumerate() {
                let (kind, call_id) = part_kind(part);
                insert_part
                    .execute(params![
                        message.id,
                        message.session_id,
                        ordinal as i64,
                        kind,
                        call_id,
                        message.created_at,
                        serde_json::to_string(part).map_err(storage)?
                    ])
                    .map_err(storage)?;
            }
        }
    }
    for table in ["session_message_legacy", "session_legacy"] {
        if table_exists(&transaction, table)? {
            transaction
                .execute_batch(&format!("DROP TABLE \"{table}\""))
                .map_err(storage)?;
        }
    }
    transaction.commit().map_err(storage)
}

fn insert_baseline_project(connection: &Connection, now: i64) -> Result<(), KernelError> {
    connection
        .execute(
            "INSERT OR IGNORE INTO project
                (id, worktree, time_created, time_updated, time_active, sandboxes)
             VALUES (?1, ?2, ?3, ?3, 0, '[]')",
            params![BASELINE_PROJECT_ID, BASELINE_PROJECT_WORKTREE, now],
        )
        .map_err(storage)?;
    Ok(())
}

fn ensure_baseline_project(connection: &Connection) -> Result<(), KernelError> {
    insert_baseline_project(connection, now_millis())
}

fn storage(error: impl std::fmt::Display) -> KernelError {
    KernelError::Storage(error.to_string())
}

fn read_saved_permission_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<SavedPermission> {
    Ok(SavedPermission {
        id: row.get(0)?,
        project_id: row.get(1)?,
        action: row.get(2)?,
        resource: row.get(3)?,
        created_at: row.get(4)?,
        updated_at: row.get(5)?,
    })
}

/// 唯一索引冲突是保存权限改名时的预期错误，其余 SQLite 失败按存储错误上报。
fn is_unique_violation(error: &rusqlite::Error) -> bool {
    matches!(
        error,
        rusqlite::Error::SqliteFailure(inner, _)
            if inner.extended_code == rusqlite::ffi::SQLITE_CONSTRAINT_UNIQUE
    )
}

fn read_session_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<SessionInfo> {
    Ok(SessionInfo {
        id: SessionId::new(row.get::<_, String>("id")?),
        title: row.get("title")?,
        created_at: row.get("time_created")?,
        updated_at: row.get("time_updated")?,
        archived: row.get::<_, Option<i64>>("time_archived")?.is_some(),
        tokens: Some(read_tokens(row)?),
        stats: read_stats(row)?,
    })
}

fn read_tokens(row: &rusqlite::Row<'_>) -> rusqlite::Result<TokenUsage> {
    let value = |name: &str| -> rusqlite::Result<u64> {
        Ok(row.get::<_, Option<i64>>(name)?.unwrap_or(0).max(0) as u64)
    };
    Ok(TokenUsage {
        input_tokens: value("tokens_input")?,
        output_tokens: value("tokens_output")?,
        reasoning_tokens: value("tokens_reasoning")?,
        cache_read_tokens: value("tokens_cache_read")?,
        cache_write_tokens: value("tokens_cache_write")?,
    })
}

fn read_stats(row: &rusqlite::Row<'_>) -> rusqlite::Result<Option<SessionStats>> {
    let Some(turns) = row.get::<_, Option<i64>>("stat_turns")? else {
        return Ok(None);
    };
    let value = |name: &str| -> rusqlite::Result<u64> {
        Ok(row.get::<_, Option<i64>>(name)?.unwrap_or(0).max(0) as u64)
    };
    Ok(Some(SessionStats {
        turns: turns.max(0) as u64,
        steps: value("stat_steps")?,
        model_time: value("stat_model_time")?,
        tool_time: value("stat_tool_time")?,
        output_tokens: value("stat_output_tokens")?,
        context_tokens: value("stat_context_tokens")?,
    }))
}

fn read_session(row: &rusqlite::Row<'_>) -> rusqlite::Result<Session> {
    let model = row
        .get::<_, Option<String>>("model")?
        .and_then(|raw| serde_json::from_str(&raw).ok());
    let metadata = row
        .get::<_, Option<String>>("metadata")?
        .and_then(|raw| serde_json::from_str(&raw).ok());
    let permissions = row
        .get::<_, Option<String>>("permission")?
        .and_then(|raw| serde_json::from_str(&raw).ok());
    Ok(Session {
        info: read_session_row(row)?,
        messages: Vec::new(),
        agent: row.get("agent")?,
        model,
        prompt: row.get("prompt")?,
        metadata,
        permissions,
        pinned: row.get::<_, Option<i64>>("time_pinned")?.is_some(),
        archived: row.get::<_, Option<i64>>("time_archived")?.is_some(),
    })
}

fn read_messages(
    connection: &Connection,
    session_id: &SessionId,
) -> Result<Vec<Message>, KernelError> {
    let mut statement = connection
        .prepare(
            "SELECT id, type, time_created, data
             FROM session_message
             WHERE session_id = ?1
             ORDER BY seq ASC",
        )
        .map_err(storage)?;
    let rows = statement
        .query_map(params![session_id.as_str()], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, String>(3)?,
            ))
        })
        .map_err(storage)?;
    let mut raw = Vec::new();
    for row in rows {
        raw.push(row.map_err(storage)?);
    }
    let mut parts_statement = connection
        .prepare(
            "SELECT data FROM session_part
             WHERE message_id = ?1
             ORDER BY ordinal ASC",
        )
        .map_err(storage)?;
    let mut messages = Vec::with_capacity(raw.len());
    for (id, role, created_at, data) in raw {
        let parts = read_message_parts(&mut parts_statement, &id)?;
        messages.push(Message {
            id: MessageId::new(id),
            role: decode_role(&role)?,
            parts,
            created_at,
            metadata: read_message_metadata(&data)?,
        });
    }
    Ok(messages)
}

fn read_message_parts(
    statement: &mut Statement<'_>,
    id: &str,
) -> Result<Vec<ContentPart>, KernelError> {
    let rows = statement
        .query_map(params![id], |row| row.get::<_, String>(0))
        .map_err(storage)?;
    let mut parts = Vec::new();
    for part in rows {
        let part = part.map_err(storage)?;
        parts.push(serde_json::from_str(&part).map_err(storage)?);
    }
    Ok(parts)
}

/// 按分页计划在 SQL 层直接取一页消息行，不加载会话的其余消息。
fn query_message_page<'c>(
    connection: &'c Connection,
    session_id: &SessionId,
    plan: &MessagePagePlan,
    anchor_seq: Option<i64>,
) -> Result<(Vec<(String, String, i64, String)>, Statement<'c>), KernelError> {
    let mut conditions = vec!["session_id = ?1".to_owned()];
    let mut args = vec![rusqlite::types::Value::Text(session_id.as_str().to_owned())];
    let mut next = 2;
    if let Some(seq) = anchor_seq {
        let operator = match plan.effective {
            MessageOrder::Asc => ">",
            MessageOrder::Desc => "<",
        };
        conditions.push(format!("seq {operator} ?{next}"));
        args.push(rusqlite::types::Value::Integer(seq));
        next += 1;
    }
    if let Some(role) = plan.role {
        conditions.push(format!("type = ?{next}"));
        args.push(rusqlite::types::Value::Text(encode_role(role)?));
        next += 1;
    }
    let direction = match plan.effective {
        MessageOrder::Asc => "ASC",
        MessageOrder::Desc => "DESC",
    };
    let sql = format!(
        "SELECT id, type, time_created, data
         FROM session_message
         WHERE {}
         ORDER BY seq {direction}
         LIMIT ?{next}",
        conditions.join(" AND ")
    );
    args.push(rusqlite::types::Value::Integer(i64::from(plan.limit)));
    let rows = {
        let mut statement = connection.prepare(&sql).map_err(storage)?;
        let rows = statement
            .query_map(rusqlite::params_from_iter(args), |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, String>(3)?,
                ))
            })
            .map_err(storage)?;
        let mut rows_out = Vec::new();
        for row in rows {
            rows_out.push(row.map_err(storage)?);
        }
        rows_out
    };
    let parts_statement = connection
        .prepare(
            "SELECT data FROM session_part
             WHERE message_id = ?1
             ORDER BY ordinal ASC",
        )
        .map_err(storage)?;
    Ok((rows, parts_statement))
}

fn read_message_metadata(
    data: &str,
) -> Result<Option<BTreeMap<String, serde_json::Value>>, KernelError> {
    let value: serde_json::Value = serde_json::from_str(data).map_err(storage)?;
    let Some(metadata) = value.get("metadata") else {
        return Ok(None);
    };
    if metadata.is_null() {
        return Ok(None);
    }
    serde_json::from_value(metadata.clone())
        .map(Some)
        .map_err(storage)
}

fn save_session(transaction: &Transaction<'_>, session: &Session) -> Result<(), KernelError> {
    let info = &session.info;
    let model = session
        .model
        .as_ref()
        .map(serde_json::to_string)
        .transpose()
        .map_err(storage)?;
    let metadata = session
        .metadata
        .as_ref()
        .map(serde_json::to_string)
        .transpose()
        .map_err(storage)?;
    let permissions = session
        .permissions
        .as_ref()
        .map(serde_json::to_string)
        .transpose()
        .map_err(storage)?;
    let now = now_millis();
    transaction
        .execute(
            "INSERT INTO session
                (id, project_id, slug, directory, title, version, time_created, time_updated,
                 agent, model, prompt, metadata, permission, time_pinned, time_archived,
                 tokens_input, tokens_output, tokens_reasoning,
                 tokens_cache_read, tokens_cache_write,
                 stat_turns, stat_steps, stat_model_time, stat_tool_time,
                 stat_output_tokens, stat_context_tokens)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8,
                     ?9, ?10, ?11, ?12, ?13, ?14, ?15,
                     ?16, ?17, ?18, ?19, ?20,
                     ?21, ?22, ?23, ?24, ?25, ?26)
             ON CONFLICT(id) DO UPDATE SET
                 title = excluded.title,
                 time_created = excluded.time_created,
                 time_updated = excluded.time_updated,
                 agent = excluded.agent,
                 model = excluded.model,
                 prompt = excluded.prompt,
                 metadata = excluded.metadata,
                 permission = excluded.permission,
                 time_pinned = excluded.time_pinned,
                 time_archived = excluded.time_archived,
                 tokens_input = excluded.tokens_input,
                 tokens_output = excluded.tokens_output,
                 tokens_reasoning = excluded.tokens_reasoning,
                 tokens_cache_read = excluded.tokens_cache_read,
                 tokens_cache_write = excluded.tokens_cache_write,
                 stat_turns = excluded.stat_turns,
                 stat_steps = excluded.stat_steps,
                 stat_model_time = excluded.stat_model_time,
                 stat_tool_time = excluded.stat_tool_time,
                 stat_output_tokens = excluded.stat_output_tokens,
                 stat_context_tokens = excluded.stat_context_tokens",
            params![
                info.id.as_str(),
                BASELINE_PROJECT_ID,
                info.id.as_str(),
                SESSION_DIRECTORY,
                info.title,
                SESSION_VERSION,
                info.created_at,
                info.updated_at,
                session.agent,
                model,
                session.prompt,
                metadata,
                permissions,
                if session.pinned { Some(now) } else { None },
                if session.archived { Some(now) } else { None },
                info.tokens
                    .map(|tokens| tokens.input_tokens as i64)
                    .unwrap_or(0),
                info.tokens
                    .map(|tokens| tokens.output_tokens as i64)
                    .unwrap_or(0),
                info.tokens
                    .map(|tokens| tokens.reasoning_tokens as i64)
                    .unwrap_or(0),
                info.tokens
                    .map(|tokens| tokens.cache_read_tokens as i64)
                    .unwrap_or(0),
                info.tokens
                    .map(|tokens| tokens.cache_write_tokens as i64)
                    .unwrap_or(0),
                info.stats.map(|stats| stats.turns as i64),
                info.stats.map(|stats| stats.steps as i64),
                info.stats.map(|stats| stats.model_time as i64),
                info.stats.map(|stats| stats.tool_time as i64),
                info.stats.map(|stats| stats.output_tokens as i64),
                info.stats.map(|stats| stats.context_tokens as i64),
            ],
        )
        .map_err(storage)?;
    Ok(())
}

fn replace_message_rows(
    transaction: &Transaction<'_>,
    session_id: &SessionId,
    messages: &[Message],
) -> Result<(), KernelError> {
    transaction
        .execute(
            "DELETE FROM session_part WHERE session_id = ?1",
            params![session_id.as_str()],
        )
        .map_err(storage)?;
    transaction
        .execute(
            "DELETE FROM session_message WHERE session_id = ?1",
            params![session_id.as_str()],
        )
        .map_err(storage)?;
    for (seq, message) in messages.iter().enumerate() {
        insert_message(transaction, session_id, message, seq as i64)?;
    }
    Ok(())
}

fn insert_message(
    transaction: &Transaction<'_>,
    session_id: &SessionId,
    message: &Message,
    seq: i64,
) -> Result<(), KernelError> {
    let role = encode_role(message.role)?;
    let mut data = serde_json::json!({
        "id": message.id.as_str(),
        "type": role,
        "time": { "created": message.created_at },
    });
    if let Some(metadata) = &message.metadata {
        data["metadata"] = serde_json::to_value(metadata).map_err(storage)?;
    }
    let data = data.to_string();
    transaction
        .execute(
            "INSERT INTO session_message
                (id, session_id, type, seq, time_created, time_updated, data)
             VALUES (?1, ?2, ?3, ?4, ?5, ?5, ?6)",
            params![
                message.id.as_str(),
                session_id.as_str(),
                role,
                seq,
                message.created_at,
                data
            ],
        )
        .map_err(storage)?;
    let mut insert_part = transaction
        .prepare(
            "INSERT INTO session_part
                (message_id, session_id, ordinal, type, call_id,
                 time_created, time_updated, data)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6, ?7)",
        )
        .map_err(storage)?;
    for (ordinal, part) in message.parts.iter().enumerate() {
        let (kind, call_id) = part_kind(part);
        insert_part
            .execute(params![
                message.id.as_str(),
                session_id.as_str(),
                ordinal as i64,
                kind,
                call_id,
                message.created_at,
                serde_json::to_string(part).map_err(storage)?
            ])
            .map_err(storage)?;
    }
    Ok(())
}

fn part_kind(part: &ContentPart) -> (&'static str, Option<&str>) {
    match part {
        ContentPart::Text { .. } => ("text", None),
        ContentPart::Reasoning { .. } => ("reasoning", None),
        ContentPart::File { .. } => ("file", None),
        ContentPart::ToolCall(call) => ("tool_call", Some(call.id.as_str())),
        ContentPart::ToolResult(result) => ("tool_result", Some(result.call_id.as_str())),
    }
}

fn encode_role(role: Role) -> Result<String, KernelError> {
    match serde_json::to_value(role).map_err(storage)? {
        serde_json::Value::String(name) => Ok(name),
        other => Err(KernelError::Storage(format!("unexpected role: {other}"))),
    }
}

fn decode_role(value: &str) -> Result<Role, KernelError> {
    let value = serde_json::Value::String(value.to_owned());
    serde_json::from_value(value).map_err(storage)
}
