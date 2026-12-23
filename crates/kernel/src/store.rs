// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 内核持久化边界：会话、凭据与账号状态；内存实现用于测试。

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};

use protocol::account::{AccountInfo, AccountState};
use protocol::credential::CredentialValue;
use protocol::id::{CredentialId, MessageId, SessionId};
use protocol::message::{Message, SessionMessagesQuery, SessionMessagesResponse};
use protocol::session::SessionInfo;

use crate::error::KernelError;
use crate::session::Session;

mod schema;
mod sqlite;
pub(crate) use sqlite::SqliteStore;

/// 内核在没有 project 概念时使用的占位项目；后续 project 域接入后由真实项目替代。
pub(crate) const BASELINE_PROJECT_ID: &str = "prj_local";

/// 一条持久化事件（`event` 表 + 所属聚合序列）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct StoredEvent {
    pub id: String,
    pub aggregate_id: String,
    pub seq: i64,
    pub created: i64,
    pub event_type: String,
    pub data: String,
}

/// 会话运行中队列条目（数据库表名沿用 `session_inbox`）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct QueueEntry {
    pub id: MessageId,
    pub session_id: SessionId,
    pub kind: String,
    pub payload: String,
    pub delivery: String,
    pub enqueued_seq: i64,
    pub time_created: i64,
}

/// 已完成的回合 diff（`session_turn_diff` 表）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TurnDiff {
    pub session_id: SessionId,
    pub from_message_id: MessageId,
    pub data: String,
    pub time_created: i64,
    pub time_updated: i64,
}

/// 已保存的“始终允许”权限记录（`permission` 表一行）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SavedPermission {
    pub id: String,
    pub project_id: String,
    pub action: String,
    pub resource: String,
    pub created_at: i64,
    pub updated_at: i64,
}

/// 存储层的凭据记录（对应 TS `credential` 表一行）。
#[derive(Clone, Debug)]
pub(crate) struct CredentialRecord {
    pub id: CredentialId,
    pub integration_id: String,
    pub label: String,
    pub value: CredentialValue,
    pub active: bool,
    pub time_created: i64,
    pub time_updated: i64,
}

/// 内核存储接口；SQLite 与内存实现共享同一套语义。
pub(crate) trait SessionStore: Send + Sync {
    fn list(&self) -> Result<Vec<SessionInfo>, KernelError>;
    fn load(&self, id: &SessionId) -> Result<Option<Session>, KernelError>;
    /// 只读会话元信息，不触碰消息表。
    fn load_info(&self, id: &SessionId) -> Result<Option<SessionInfo>, KernelError>;
    /// 按游标分页读取消息；会话不存在返回 `None`，锚点不存在返回空页。
    fn message_page(
        &self,
        session_id: &SessionId,
        query: &SessionMessagesQuery,
    ) -> Result<Option<SessionMessagesResponse>, KernelError>;
    fn save(&self, session: &Session) -> Result<(), KernelError>;
    /// 只更新会话自身与元数据列，不触碰已存消息。
    fn save_meta(&self, session: &Session) -> Result<(), KernelError>;
    /// 追加一条消息到会话时间线末尾；只写新增行，不重写已有消息。
    fn append_message(&self, session_id: &SessionId, message: &Message) -> Result<(), KernelError>;
    /// 原子替换会话的全部消息并更新会话更新时间，不触碰其他会话元数据。
    fn replace_messages(
        &self,
        session_id: &SessionId,
        messages: &[Message],
        updated_at: i64,
    ) -> Result<(), KernelError>;

    /// 为聚合追加一条 durable event，自动分配聚合内递增序号。
    fn append_event(
        &self,
        aggregate_id: &str,
        event_type: &str,
        data: &str,
    ) -> Result<StoredEvent, KernelError>;
    /// 读取聚合中 `seq > after_seq` 的事件，按序号升序。
    fn load_events(
        &self,
        aggregate_id: &str,
        after_seq: i64,
    ) -> Result<Vec<StoredEvent>, KernelError>;

    fn queue_enqueue(
        &self,
        session_id: &SessionId,
        kind: &str,
        payload: &str,
        delivery: &str,
    ) -> Result<QueueEntry, KernelError>;
    fn queue_list(&self, session_id: &SessionId) -> Result<Vec<QueueEntry>, KernelError>;
    fn queue_remove(&self, id: &MessageId) -> Result<bool, KernelError>;
    fn queue_update_delivery(&self, id: &MessageId, delivery: &str) -> Result<bool, KernelError>;

    fn put_turn_diff(
        &self,
        session_id: &SessionId,
        from_message_id: &MessageId,
        data: &str,
    ) -> Result<(), KernelError>;
    fn turn_diffs(&self, session_id: &SessionId) -> Result<Vec<TurnDiff>, KernelError>;
    fn get_turn_diff(
        &self,
        session_id: &SessionId,
        from_message_id: &MessageId,
    ) -> Result<Option<TurnDiff>, KernelError>;

    /// 已保存权限，按创建时间与 id 升序；`project_id` 为空时返回全部项目。
    fn permission_saved_list(
        &self,
        project_id: Option<&str>,
    ) -> Result<Vec<SavedPermission>, KernelError>;
    /// 为项目追加允许规则；已存在的 `(project, action, resource)` 会被忽略。
    fn permission_saved_add(
        &self,
        project_id: &str,
        action: &str,
        resources: &[String],
    ) -> Result<(), KernelError>;
    /// 修改已保存规则的动作或资源；不存在或与现有规则冲突时返回错误。
    fn permission_saved_update(
        &self,
        id: &str,
        action: Option<&str>,
        resource: Option<&str>,
    ) -> Result<SavedPermission, KernelError>;
    fn permission_saved_remove(&self, id: &str) -> Result<bool, KernelError>;

    /// 全部凭据，按创建顺序（`time_created`, `id`）升序。
    fn credentials(&self) -> Result<Vec<CredentialRecord>, KernelError>;
    fn credential(&self, id: &CredentialId) -> Result<Option<CredentialRecord>, KernelError>;
    /// 某个集成当前选中的凭据：`active`、创建时间与 `id` 依次降序取第一。
    fn credential_current(
        &self,
        integration_id: &str,
    ) -> Result<Option<CredentialRecord>, KernelError>;
    fn insert_credential(&self, record: &CredentialRecord) -> Result<(), KernelError>;
    fn update_credential(
        &self,
        id: &CredentialId,
        label: Option<&str>,
        value: Option<&CredentialValue>,
    ) -> Result<(), KernelError>;
    fn delete_credential(&self, id: &CredentialId) -> Result<bool, KernelError>;
    fn set_credential_active(
        &self,
        id: &CredentialId,
        active: bool,
        now: i64,
    ) -> Result<(), KernelError>;
    fn deactivate_credentials(&self, integration_id: &str, now: i64) -> Result<(), KernelError>;

    fn accounts(&self) -> Result<Vec<AccountInfo>, KernelError>;
    fn account(&self, id: &str) -> Result<Option<AccountInfo>, KernelError>;
    fn save_account(&self, account: &AccountInfo) -> Result<(), KernelError>;
    fn delete_account(&self, id: &str) -> Result<bool, KernelError>;
    fn account_state(&self) -> Result<AccountState, KernelError>;
    fn save_account_state(&self, state: &AccountState) -> Result<(), KernelError>;

    fn kv_get(&self, key: &str) -> Result<Option<String>, KernelError>;
    fn kv_set(&self, key: &str, value: &str) -> Result<(), KernelError>;
    fn kv_delete(&self, key: &str) -> Result<bool, KernelError>;
    /// 返回键以 `prefix` 开头的全部键值对，按 key 升序。
    fn kv_scan(&self, prefix: &str) -> Result<Vec<(String, String)>, KernelError>;
}

/// 内存实现；测试与未配置数据库时使用。
#[derive(Default)]
pub(crate) struct MemoryStore {
    sessions: Mutex<HashMap<SessionId, Session>>,
    events: Mutex<Vec<StoredEvent>>,
    queue: Mutex<Vec<QueueEntry>>,
    turn_diffs: Mutex<Vec<TurnDiff>>,
    permissions: Mutex<Vec<SavedPermission>>,
    credentials: Mutex<Vec<CredentialRecord>>,
    accounts: Mutex<Vec<AccountInfo>>,
    account_state: Mutex<AccountState>,
    kv: Mutex<HashMap<String, String>>,
}

impl MemoryStore {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    fn sessions_guard(&self) -> MutexGuard<'_, HashMap<SessionId, Session>> {
        lock(&self.sessions)
    }

    fn credentials_guard(&self) -> MutexGuard<'_, Vec<CredentialRecord>> {
        lock(&self.credentials)
    }

    fn accounts_guard(&self) -> MutexGuard<'_, Vec<AccountInfo>> {
        lock(&self.accounts)
    }

    fn state_guard(&self) -> MutexGuard<'_, AccountState> {
        lock(&self.account_state)
    }

    fn events_guard(&self) -> MutexGuard<'_, Vec<StoredEvent>> {
        lock(&self.events)
    }

    fn queue_guard(&self) -> MutexGuard<'_, Vec<QueueEntry>> {
        lock(&self.queue)
    }

    fn turn_diffs_guard(&self) -> MutexGuard<'_, Vec<TurnDiff>> {
        lock(&self.turn_diffs)
    }

    fn permissions_guard(&self) -> MutexGuard<'_, Vec<SavedPermission>> {
        lock(&self.permissions)
    }

    fn kv_guard(&self) -> MutexGuard<'_, HashMap<String, String>> {
        lock(&self.kv)
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl SessionStore for MemoryStore {
    fn list(&self) -> Result<Vec<SessionInfo>, KernelError> {
        let mut sessions: Vec<SessionInfo> = self
            .sessions_guard()
            .values()
            .map(|session| session.info.clone())
            .collect();
        sessions.sort_by_key(|session| std::cmp::Reverse(session.updated_at));
        Ok(sessions)
    }

    fn load(&self, id: &SessionId) -> Result<Option<Session>, KernelError> {
        Ok(self.sessions_guard().get(id).cloned())
    }

    fn load_info(&self, id: &SessionId) -> Result<Option<SessionInfo>, KernelError> {
        Ok(self
            .sessions_guard()
            .get(id)
            .map(|session| session.info.clone()))
    }

    fn message_page(
        &self,
        session_id: &SessionId,
        query: &SessionMessagesQuery,
    ) -> Result<Option<SessionMessagesResponse>, KernelError> {
        let sessions = self.sessions_guard();
        let Some(session) = sessions.get(session_id) else {
            return Ok(None);
        };
        session.message_page(query).map(Some)
    }

    fn save(&self, session: &Session) -> Result<(), KernelError> {
        self.sessions_guard()
            .insert(session.info.id.clone(), session.clone());
        Ok(())
    }

    fn save_meta(&self, session: &Session) -> Result<(), KernelError> {
        let mut sessions = self.sessions_guard();
        let Some(stored) = sessions.get_mut(&session.info.id) else {
            return Err(KernelError::SessionNotFound(session.info.id.clone()));
        };
        stored.info = session.info.clone();
        stored.agent = session.agent.clone();
        stored.model = session.model.clone();
        stored.prompt = session.prompt.clone();
        stored.metadata = session.metadata.clone();
        stored.permissions = session.permissions.clone();
        stored.pinned = session.pinned;
        stored.archived = session.archived;
        Ok(())
    }

    fn append_message(&self, session_id: &SessionId, message: &Message) -> Result<(), KernelError> {
        let mut sessions = self.sessions_guard();
        let session = sessions
            .get_mut(session_id)
            .ok_or_else(|| KernelError::SessionNotFound(session_id.clone()))?;
        session.append(message.clone());
        Ok(())
    }

    fn replace_messages(
        &self,
        session_id: &SessionId,
        messages: &[Message],
        updated_at: i64,
    ) -> Result<(), KernelError> {
        let mut sessions = self.sessions_guard();
        let session = sessions
            .get_mut(session_id)
            .ok_or_else(|| KernelError::SessionNotFound(session_id.clone()))?;
        session.messages = messages.to_vec();
        session.info.updated_at = updated_at;
        Ok(())
    }

    fn append_event(
        &self,
        aggregate_id: &str,
        event_type: &str,
        data: &str,
    ) -> Result<StoredEvent, KernelError> {
        let mut events = self.events_guard();
        let seq = events
            .iter()
            .filter(|event| event.aggregate_id == aggregate_id)
            .map(|event| event.seq)
            .max()
            .unwrap_or(0)
            + 1;
        let event = StoredEvent {
            id: crate::ids::event_id(),
            aggregate_id: aggregate_id.to_owned(),
            seq,
            created: crate::clock::now_millis(),
            event_type: event_type.to_owned(),
            data: data.to_owned(),
        };
        events.push(event.clone());
        Ok(event)
    }

    fn load_events(
        &self,
        aggregate_id: &str,
        after_seq: i64,
    ) -> Result<Vec<StoredEvent>, KernelError> {
        let mut events: Vec<StoredEvent> = self
            .events_guard()
            .iter()
            .filter(|event| event.aggregate_id == aggregate_id && event.seq > after_seq)
            .cloned()
            .collect();
        events.sort_by_key(|event| event.seq);
        Ok(events)
    }

    fn queue_enqueue(
        &self,
        session_id: &SessionId,
        kind: &str,
        payload: &str,
        delivery: &str,
    ) -> Result<QueueEntry, KernelError> {
        let mut queue = self.queue_guard();
        let enqueued_seq = queue
            .iter()
            .filter(|entry| &entry.session_id == session_id)
            .map(|entry| entry.enqueued_seq)
            .max()
            .unwrap_or(0)
            + 1;
        let entry = QueueEntry {
            id: crate::ids::message_id(),
            session_id: session_id.clone(),
            kind: kind.to_owned(),
            payload: payload.to_owned(),
            delivery: delivery.to_owned(),
            enqueued_seq,
            time_created: crate::clock::now_millis(),
        };
        queue.push(entry.clone());
        Ok(entry)
    }

    fn queue_list(&self, session_id: &SessionId) -> Result<Vec<QueueEntry>, KernelError> {
        let mut entries: Vec<QueueEntry> = self
            .queue_guard()
            .iter()
            .filter(|entry| &entry.session_id == session_id)
            .cloned()
            .collect();
        entries.sort_by_key(|entry| entry.enqueued_seq);
        Ok(entries)
    }

    fn queue_remove(&self, id: &MessageId) -> Result<bool, KernelError> {
        let mut queue = self.queue_guard();
        let before = queue.len();
        queue.retain(|entry| &entry.id != id);
        Ok(queue.len() != before)
    }

    fn queue_update_delivery(&self, id: &MessageId, delivery: &str) -> Result<bool, KernelError> {
        let mut queue = self.queue_guard();
        let Some(entry) = queue.iter_mut().find(|entry| &entry.id == id) else {
            return Ok(false);
        };
        entry.delivery = delivery.to_owned();
        Ok(true)
    }

    fn put_turn_diff(
        &self,
        session_id: &SessionId,
        from_message_id: &MessageId,
        data: &str,
    ) -> Result<(), KernelError> {
        let now = crate::clock::now_millis();
        let mut diffs = self.turn_diffs_guard();
        if let Some(existing) = diffs
            .iter_mut()
            .find(|diff| &diff.session_id == session_id && &diff.from_message_id == from_message_id)
        {
            existing.data = data.to_owned();
            existing.time_updated = now;
            return Ok(());
        }
        diffs.push(TurnDiff {
            session_id: session_id.clone(),
            from_message_id: from_message_id.clone(),
            data: data.to_owned(),
            time_created: now,
            time_updated: now,
        });
        Ok(())
    }

    fn turn_diffs(&self, session_id: &SessionId) -> Result<Vec<TurnDiff>, KernelError> {
        let mut diffs: Vec<TurnDiff> = self
            .turn_diffs_guard()
            .iter()
            .filter(|diff| &diff.session_id == session_id)
            .cloned()
            .collect();
        diffs.sort_by(|left, right| {
            left.time_created.cmp(&right.time_created).then_with(|| {
                left.from_message_id
                    .as_str()
                    .cmp(right.from_message_id.as_str())
            })
        });
        Ok(diffs)
    }

    fn get_turn_diff(
        &self,
        session_id: &SessionId,
        from_message_id: &MessageId,
    ) -> Result<Option<TurnDiff>, KernelError> {
        Ok(self
            .turn_diffs_guard()
            .iter()
            .find(|diff| &diff.session_id == session_id && &diff.from_message_id == from_message_id)
            .cloned())
    }

    fn permission_saved_list(
        &self,
        project_id: Option<&str>,
    ) -> Result<Vec<SavedPermission>, KernelError> {
        let mut items: Vec<SavedPermission> = self
            .permissions_guard()
            .iter()
            .filter(|item| project_id.map_or(true, |project| item.project_id == project))
            .cloned()
            .collect();
        items.sort_by(|left, right| {
            left.created_at
                .cmp(&right.created_at)
                .then_with(|| left.id.cmp(&right.id))
        });
        Ok(items)
    }

    fn permission_saved_add(
        &self,
        project_id: &str,
        action: &str,
        resources: &[String],
    ) -> Result<(), KernelError> {
        let mut items = self.permissions_guard();
        let now = crate::clock::now_millis();
        for resource in resources {
            let exists = items.iter().any(|item| {
                item.project_id == project_id && item.action == action && &item.resource == resource
            });
            if exists {
                continue;
            }
            items.push(SavedPermission {
                id: crate::ids::permission_saved_id(),
                project_id: project_id.to_owned(),
                action: action.to_owned(),
                resource: resource.clone(),
                created_at: now,
                updated_at: now,
            });
        }
        Ok(())
    }

    fn permission_saved_update(
        &self,
        id: &str,
        action: Option<&str>,
        resource: Option<&str>,
    ) -> Result<SavedPermission, KernelError> {
        let mut items = self.permissions_guard();
        let Some(index) = items.iter().position(|item| item.id == id) else {
            return Err(KernelError::PermissionSavedNotFound(id.to_owned()));
        };
        let action = action.unwrap_or(&items[index].action).to_owned();
        let resource = resource.unwrap_or(&items[index].resource).to_owned();
        let project_id = items[index].project_id.clone();
        let conflict = items.iter().enumerate().any(|(position, item)| {
            position != index
                && item.project_id == project_id
                && item.action == action
                && item.resource == resource
        });
        if conflict {
            return Err(KernelError::PermissionSavedConflict { action, resource });
        }
        let updated = SavedPermission {
            action,
            resource,
            updated_at: crate::clock::now_millis(),
            ..items[index].clone()
        };
        items[index] = updated.clone();
        Ok(updated)
    }

    fn permission_saved_remove(&self, id: &str) -> Result<bool, KernelError> {
        let mut items = self.permissions_guard();
        let before = items.len();
        items.retain(|item| item.id != id);
        Ok(items.len() != before)
    }

    fn credentials(&self) -> Result<Vec<CredentialRecord>, KernelError> {
        let mut rows = self.credentials_guard().clone();
        rows.sort_by(|left, right| {
            left.time_created
                .cmp(&right.time_created)
                .then_with(|| left.id.as_str().cmp(right.id.as_str()))
        });
        Ok(rows)
    }

    fn credential(&self, id: &CredentialId) -> Result<Option<CredentialRecord>, KernelError> {
        Ok(self
            .credentials_guard()
            .iter()
            .find(|row| &row.id == id)
            .cloned())
    }

    fn credential_current(
        &self,
        integration_id: &str,
    ) -> Result<Option<CredentialRecord>, KernelError> {
        Ok(self
            .credentials_guard()
            .iter()
            .filter(|row| row.integration_id == integration_id)
            .max_by(|left, right| {
                left.active
                    .cmp(&right.active)
                    .then_with(|| left.time_created.cmp(&right.time_created))
                    .then_with(|| left.id.as_str().cmp(right.id.as_str()))
            })
            .cloned())
    }

    fn insert_credential(&self, record: &CredentialRecord) -> Result<(), KernelError> {
        let mut rows = self.credentials_guard();
        if rows.iter().any(|row| row.id == record.id) {
            return Err(KernelError::Storage(format!(
                "credential already exists: {}",
                record.id
            )));
        }
        rows.push(record.clone());
        Ok(())
    }

    fn update_credential(
        &self,
        id: &CredentialId,
        label: Option<&str>,
        value: Option<&CredentialValue>,
    ) -> Result<(), KernelError> {
        if let Some(row) = self
            .credentials_guard()
            .iter_mut()
            .find(|row| &row.id == id)
        {
            if let Some(label) = label {
                row.label = label.to_owned();
            }
            if let Some(value) = value {
                row.value = value.clone();
            }
            row.time_updated = crate::clock::now_millis();
        }
        Ok(())
    }

    fn delete_credential(&self, id: &CredentialId) -> Result<bool, KernelError> {
        let mut rows = self.credentials_guard();
        let before = rows.len();
        rows.retain(|row| &row.id != id);
        Ok(rows.len() != before)
    }

    fn set_credential_active(
        &self,
        id: &CredentialId,
        active: bool,
        now: i64,
    ) -> Result<(), KernelError> {
        if let Some(row) = self
            .credentials_guard()
            .iter_mut()
            .find(|row| &row.id == id)
        {
            row.active = active;
            row.time_updated = now;
        }
        Ok(())
    }

    fn deactivate_credentials(&self, integration_id: &str, now: i64) -> Result<(), KernelError> {
        for row in self
            .credentials_guard()
            .iter_mut()
            .filter(|row| row.integration_id == integration_id)
        {
            row.active = false;
            row.time_updated = now;
        }
        Ok(())
    }

    fn accounts(&self) -> Result<Vec<AccountInfo>, KernelError> {
        let mut rows = self.accounts_guard().clone();
        rows.sort_by(|left, right| {
            left.time_created
                .cmp(&right.time_created)
                .then_with(|| left.id.cmp(&right.id))
        });
        Ok(rows)
    }

    fn account(&self, id: &str) -> Result<Option<AccountInfo>, KernelError> {
        Ok(self
            .accounts_guard()
            .iter()
            .find(|account| account.id == id)
            .cloned())
    }

    fn save_account(&self, account: &AccountInfo) -> Result<(), KernelError> {
        let mut rows = self.accounts_guard();
        match rows.iter_mut().find(|row| row.id == account.id) {
            Some(existing) => *existing = account.clone(),
            None => rows.push(account.clone()),
        }
        Ok(())
    }

    fn delete_account(&self, id: &str) -> Result<bool, KernelError> {
        let mut rows = self.accounts_guard();
        let before = rows.len();
        rows.retain(|account| account.id != id);
        Ok(rows.len() != before)
    }

    fn account_state(&self) -> Result<AccountState, KernelError> {
        Ok(self.state_guard().clone())
    }

    fn save_account_state(&self, state: &AccountState) -> Result<(), KernelError> {
        *self.state_guard() = state.clone();
        Ok(())
    }

    fn kv_get(&self, key: &str) -> Result<Option<String>, KernelError> {
        Ok(self.kv_guard().get(key).cloned())
    }

    fn kv_set(&self, key: &str, value: &str) -> Result<(), KernelError> {
        self.kv_guard().insert(key.to_owned(), value.to_owned());
        Ok(())
    }

    fn kv_delete(&self, key: &str) -> Result<bool, KernelError> {
        Ok(self.kv_guard().remove(key).is_some())
    }

    fn kv_scan(&self, prefix: &str) -> Result<Vec<(String, String)>, KernelError> {
        let kv = self.kv_guard();
        let mut entries: Vec<(String, String)> = kv
            .iter()
            .filter(|(key, _)| key.starts_with(prefix))
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect();
        entries.sort_by(|left, right| left.0.cmp(&right.0));
        Ok(entries)
    }
}
