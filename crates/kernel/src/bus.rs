// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 内核事件总线：实时事件与 durable 会话日志分开广播。
//!
//! 实时事件走 [`EventBus::publish`]；durable 会话日志先写入存储，再经
//! [`EventBus::publish_log`] 通知 `session.log` 的 follow 订阅者。

use protocol::event::Event;
use protocol::id::SessionId;
use protocol::session::SessionLogEntry;
use serde_json::Value;
use tokio::sync::broadcast;

use crate::error::KernelError;
use crate::store::{SessionStore, StoredEvent};

const CAPACITY: usize = 1024;

/// 一条带所属会话的 durable 日志记录。
#[derive(Clone, Debug)]
pub struct LogEvent {
    pub session_id: SessionId,
    pub entry: SessionLogEntry,
}

/// 内核事件总线；所有事件都从这里分发给订阅者。
#[derive(Clone)]
pub(crate) struct EventBus {
    sender: broadcast::Sender<Event>,
    log: broadcast::Sender<LogEvent>,
}

impl EventBus {
    pub(crate) fn new() -> Self {
        let (sender, _) = broadcast::channel(CAPACITY);
        let (log, _) = broadcast::channel(CAPACITY);
        Self { sender, log }
    }

    pub(crate) fn publish(&self, event: Event) {
        let _ = self.sender.send(event);
    }

    pub(crate) fn publish_log(&self, event: LogEvent) {
        let _ = self.log.send(event);
    }

    pub(crate) fn subscribe(&self) -> broadcast::Receiver<Event> {
        self.sender.subscribe()
    }

    pub(crate) fn subscribe_log(&self) -> broadcast::Receiver<LogEvent> {
        self.log.subscribe()
    }

    /// 写入一条 durable 会话日志并通知 follow 订阅者。
    pub(crate) fn record(
        &self,
        store: &dyn SessionStore,
        session_id: &SessionId,
        kind: &str,
        data: Value,
    ) -> Result<SessionLogEntry, KernelError> {
        let stored = store.append_event(session_id.as_str(), kind, &data.to_string())?;
        let entry = log_entry(stored, data);
        self.publish_log(LogEvent {
            session_id: session_id.clone(),
            entry: entry.clone(),
        });
        Ok(entry)
    }

    /// 把事件写成 durable 日志并广播给实时订阅者。
    pub(crate) fn emit(
        &self,
        store: &dyn SessionStore,
        session_id: &SessionId,
        event: Event,
    ) -> Result<(), KernelError> {
        let mut data = serde_json::to_value(&event).map_err(|error| {
            KernelError::Storage(format!("failed to encode event: {error}"))
        })?;
        if let Some(object) = data.as_object_mut() {
            object.remove("type");
        }
        self.record(store, session_id, event.name(), data)?;
        self.publish(event);
        Ok(())
    }
}

/// 把存储行还原成协议日志条目。
pub(crate) fn log_entry(stored: StoredEvent, data: Value) -> SessionLogEntry {
    SessionLogEntry {
        id: stored.id,
        seq: stored.seq,
        created: stored.created,
        kind: stored.event_type,
        data,
    }
}
