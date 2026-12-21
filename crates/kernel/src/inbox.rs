// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 会话输入队列（对应 TS `SessionInbox`）：尚未投递给会话执行的条目。
//!
//! 本模块只依赖 [`SessionStore`] 与 [`EventBus`]，不持有运行时状态，便于
//! `runtime.rs` 同步调用。存储行把类型、载荷与投递方式分开保存；这里负责
//! 组装协议类型、校验归属，并把变更写入 durable 会话日志。
//!
//! 简化说明：
//! - TS 的 durable 事件由总线投影器落库；这里先执行存储变更，再写日志，
//!   两者不在同一事务中。
//! - `user` 载荷中的文件不对外部化到 blob 表，直接以 JSON 保存。
//! - `session.inbox.cancelled` 省略了跨会话取消才有的 `by` 字段。
//! - 入队接口由存储生成 id，不复现 TS 的 `reconcile` 与重复压缩去重。

use protocol::id::{MessageId, SessionId};
use protocol::inbox::{CompactionPayload, InboxDelivery, InboxInfo, InboxItem};
use protocol::inbox::{InboxTime, MovePayload, SyntheticPayload, UserPayload};
use serde::de::DeserializeOwned;
use serde_json::json;

use crate::bus::EventBus;
use crate::error::KernelError;
use crate::store::{InboxEntry, SessionStore};

/// 把一条待办输入加入会话队列，并确认会话存在且未归档。
///
/// TS 中 `prompt`、合成消息、压缩等入口都经由 `Session.getOpen` 拒绝归档会话，
/// 因此这里同样以 [`KernelError::SessionArchived`] 拒绝已归档会话。
pub(crate) fn enqueue(
    store: &dyn SessionStore,
    bus: &EventBus,
    session_id: &SessionId,
    item: InboxItem,
) -> Result<InboxInfo, KernelError> {
    let session = store
        .load(session_id)?
        .ok_or_else(|| KernelError::SessionNotFound(session_id.clone()))?;
    if session.archived {
        return Err(KernelError::SessionArchived(session_id.clone()));
    }
    let kind = item.kind();
    let delivery = item.delivery().as_str();
    let payload = payload_json(&item)?;
    let entry = store.inbox_enqueue(session_id, kind, &payload, delivery)?;
    bus.record(
        store,
        session_id,
        "session.inbox.enqueued",
        json!({
            "sessionID": session_id,
            "inboxID": &entry.id,
            "item": &item,
        }),
    )?;
    Ok(InboxInfo {
        id: entry.id,
        session_id: session_id.clone(),
        time: InboxTime {
            created: entry.time_created,
        },
        item,
    })
}

/// 读取会话的全部待办条目，按入队顺序排列。
pub(crate) fn list(
    store: &dyn SessionStore,
    session_id: &SessionId,
) -> Result<Vec<InboxInfo>, KernelError> {
    store
        .inbox_list(session_id)?
        .into_iter()
        .map(info_from_entry)
        .collect()
}

/// 取消会话内指定的待办条目。
///
/// 与 TS 一致，取消本身不校验归档状态。
pub(crate) fn cancel(
    store: &dyn SessionStore,
    bus: &EventBus,
    session_id: &SessionId,
    inbox_id: &MessageId,
) -> Result<(), KernelError> {
    if find_entry(store, session_id, inbox_id)?.is_none() {
        return Err(not_found(inbox_id));
    }
    if !store.inbox_remove(inbox_id)? {
        return Err(not_found(inbox_id));
    }
    bus.record(
        store,
        session_id,
        "session.inbox.cancelled",
        json!({
            "sessionID": session_id,
            "inboxID": inbox_id,
        }),
    )?;
    Ok(())
}

/// 修改会话内指定条目的投递方式。
///
/// TS 只有在改为 `steer` 时才拒绝归档会话，改为 `kinbox` 允许；这里保持
/// 中性，归档校验留给调用方按具体变更决定。
pub(crate) fn update_delivery(
    store: &dyn SessionStore,
    bus: &EventBus,
    session_id: &SessionId,
    inbox_id: &MessageId,
    delivery: InboxDelivery,
) -> Result<(), KernelError> {
    if find_entry(store, session_id, inbox_id)?.is_none() {
        return Err(not_found(inbox_id));
    }
    if !store.inbox_update_delivery(inbox_id, delivery.as_str())? {
        return Err(not_found(inbox_id));
    }
    bus.record(
        store,
        session_id,
        "session.inbox.delivery.changed",
        json!({
            "sessionID": session_id,
            "inboxID": inbox_id,
            "delivery": delivery.as_str(),
        }),
    )?;
    Ok(())
}

fn find_entry(
    store: &dyn SessionStore,
    session_id: &SessionId,
    inbox_id: &MessageId,
) -> Result<Option<InboxEntry>, KernelError> {
    Ok(store
        .inbox_list(session_id)?
        .into_iter()
        .find(|entry| &entry.id == inbox_id))
}

fn not_found(inbox_id: &MessageId) -> KernelError {
    KernelError::InvalidRequest(format!("inbox item not found: {inbox_id}"))
}

/// 只序列化与条目类型对应的载荷对象，`type` 与 `delivery` 由存储列保存。
fn payload_json(item: &InboxItem) -> Result<String, KernelError> {
    let encoded = match item {
        InboxItem::User { payload, .. } => serde_json::to_string(payload),
        InboxItem::Synthetic { payload, .. } => serde_json::to_string(payload),
        InboxItem::Compaction { payload, .. } => serde_json::to_string(payload),
        InboxItem::Move { payload, .. } => serde_json::to_string(payload),
    };
    encoded.map_err(|error| {
        let message = format!("encode inbox payload: {error}");
        KernelError::Storage(message)
    })
}

fn info_from_entry(entry: InboxEntry) -> Result<InboxInfo, KernelError> {
    let delivery = InboxDelivery::parse(&entry.delivery).ok_or_else(|| {
        let message = format!("invalid inbox delivery: {}", entry.delivery);
        KernelError::Storage(message)
    })?;
    let item = match entry.kind.as_str() {
        "user" => InboxItem::User {
            payload: decode::<UserPayload>(&entry.payload)?,
            delivery,
        },
        "synthetic" => InboxItem::Synthetic {
            payload: decode::<SyntheticPayload>(&entry.payload)?,
            delivery,
        },
        "compaction" => InboxItem::Compaction {
            payload: decode::<CompactionPayload>(&entry.payload)?,
            delivery,
        },
        "move" => InboxItem::Move {
            payload: decode::<MovePayload>(&entry.payload)?,
            delivery,
        },
        kind => {
            return Err(KernelError::Storage(format!(
                "unknown inbox item kind: {kind}"
            )));
        }
    };
    Ok(InboxInfo {
        id: entry.id,
        session_id: entry.session_id,
        time: InboxTime {
            created: entry.time_created,
        },
        item,
    })
}

fn decode<T: DeserializeOwned>(payload: &str) -> Result<T, KernelError> {
    serde_json::from_str(payload).map_err(|error| {
        let message = format!("corrupt inbox payload: {error}");
        KernelError::Storage(message)
    })
}
