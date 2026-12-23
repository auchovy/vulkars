// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 会话运行中等待队列：尚未投递给会话执行的条目。
//!
//! 本模块只依赖 [`SessionStore`] 与 [`EventBus`]，不持有运行时状态，便于
//! `runtime.rs` 同步调用。存储行把类型、载荷与投递方式分开保存；这里负责
//! 组装协议类型、校验归属，并把每次变更写入 durable 会话日志与实时事件总线。
//!
//! 数据库表名沿用 `session_inbox` 以兼容既有 schema；Rust 侧统一使用
//! `queue` 命名，避免与跨会话的收件箱待办页混淆。

use protocol::event::Event;
use protocol::id::{MessageId, SessionId};
use protocol::queue::{
    CompactionPayload, MovePayload, QueueDelivery, QueueInfo, QueueItem, QueueTime,
    SyntheticPayload, UserPayload,
};
use serde::de::DeserializeOwned;

use crate::bus::EventBus;
use crate::error::KernelError;
use crate::store::{QueueEntry, SessionStore};

/// 把一条待办输入加入会话队列，并确认会话存在且未归档。
///
/// TS 中 `prompt`、合成消息、压缩等入口都经由 `Session.getOpen` 拒绝归档会话，
/// 因此这里同样以 [`KernelError::SessionArchived`] 拒绝已归档会话。
pub(crate) fn enqueue(
    store: &dyn SessionStore,
    bus: &EventBus,
    session_id: &SessionId,
    item: QueueItem,
) -> Result<QueueInfo, KernelError> {
    let session = store
        .load(session_id)?
        .ok_or_else(|| KernelError::SessionNotFound(session_id.clone()))?;
    if session.archived {
        return Err(KernelError::SessionArchived(session_id.clone()));
    }
    let kind = item.kind();
    let delivery = item.delivery().as_str();
    let payload = payload_json(&item)?;
    let entry = store.queue_enqueue(session_id, kind, &payload, delivery)?;
    bus.emit(
        store,
        session_id,
        Event::QueueEnqueued {
            session_id: session_id.clone(),
            queue_id: entry.id.clone(),
            item: item.clone(),
        },
    )?;
    Ok(QueueInfo {
        id: entry.id,
        session_id: session_id.clone(),
        time: QueueTime {
            created: entry.time_created,
        },
        item,
    })
}

/// 读取会话的全部队列条目，按入队顺序排列。
pub(crate) fn list(
    store: &dyn SessionStore,
    session_id: &SessionId,
) -> Result<Vec<QueueInfo>, KernelError> {
    store
        .queue_list(session_id)?
        .into_iter()
        .map(info_from_entry)
        .collect()
}

/// 取消会话内指定的队列条目。
///
/// 与 TS 一致，取消本身不校验归档状态。
pub(crate) fn cancel(
    store: &dyn SessionStore,
    bus: &EventBus,
    session_id: &SessionId,
    queue_id: &MessageId,
) -> Result<(), KernelError> {
    if find_entry(store, session_id, queue_id)?.is_none() {
        return Err(not_found(queue_id));
    }
    if !store.queue_remove(queue_id)? {
        return Err(not_found(queue_id));
    }
    bus.emit(
        store,
        session_id,
        Event::QueueCancelled {
            session_id: session_id.clone(),
            queue_id: queue_id.clone(),
        },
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
    queue_id: &MessageId,
    delivery: QueueDelivery,
) -> Result<(), KernelError> {
    if find_entry(store, session_id, queue_id)?.is_none() {
        return Err(not_found(queue_id));
    }
    if !store.queue_update_delivery(queue_id, delivery.as_str())? {
        return Err(not_found(queue_id));
    }
    bus.emit(
        store,
        session_id,
        Event::QueueDeliveryChanged {
            session_id: session_id.clone(),
            queue_id: queue_id.clone(),
            delivery,
        },
    )?;
    Ok(())
}

/// 记录条目已经投递并广播实时事件。
pub(crate) fn delivered(
    store: &dyn SessionStore,
    bus: &EventBus,
    session_id: &SessionId,
    queue_id: &MessageId,
) -> Result<(), KernelError> {
    bus.emit(
        store,
        session_id,
        Event::QueueDelivered {
            session_id: session_id.clone(),
            queue_id: queue_id.clone(),
        },
    )
    .map(|_| ())
}

fn find_entry(
    store: &dyn SessionStore,
    session_id: &SessionId,
    queue_id: &MessageId,
) -> Result<Option<QueueEntry>, KernelError> {
    Ok(store
        .queue_list(session_id)?
        .into_iter()
        .find(|entry| &entry.id == queue_id))
}

fn not_found(queue_id: &MessageId) -> KernelError {
    KernelError::InvalidRequest(format!("queue item not found: {queue_id}"))
}

/// 只序列化与条目类型对应的载荷对象，`type` 与 `delivery` 由存储列保存。
fn payload_json(item: &QueueItem) -> Result<String, KernelError> {
    let encoded = match item {
        QueueItem::User { payload, .. } => serde_json::to_string(payload),
        QueueItem::Synthetic { payload, .. } => serde_json::to_string(payload),
        QueueItem::Compaction { payload, .. } => serde_json::to_string(payload),
        QueueItem::Move { payload, .. } => serde_json::to_string(payload),
    };
    encoded.map_err(|error| {
        let message = format!("encode queue payload: {error}");
        KernelError::Storage(message)
    })
}

fn info_from_entry(entry: QueueEntry) -> Result<QueueInfo, KernelError> {
    let delivery = QueueDelivery::parse(&entry.delivery).ok_or_else(|| {
        let message = format!("invalid queue delivery: {}", entry.delivery);
        KernelError::Storage(message)
    })?;
    let item = match entry.kind.as_str() {
        "user" => QueueItem::User {
            payload: decode::<UserPayload>(&entry.payload)?,
            delivery,
        },
        "synthetic" => QueueItem::Synthetic {
            payload: decode::<SyntheticPayload>(&entry.payload)?,
            delivery,
        },
        "compaction" => QueueItem::Compaction {
            payload: decode::<CompactionPayload>(&entry.payload)?,
            delivery,
        },
        "move" => QueueItem::Move {
            payload: decode::<MovePayload>(&entry.payload)?,
            delivery,
        },
        kind => {
            return Err(KernelError::Storage(format!(
                "unknown queue item kind: {kind}"
            )));
        }
    };
    Ok(QueueInfo {
        id: entry.id,
        session_id: entry.session_id,
        time: QueueTime {
            created: entry.time_created,
        },
        item,
    })
}

fn decode<T: DeserializeOwned>(payload: &str) -> Result<T, KernelError> {
    serde_json::from_str(payload).map_err(|error| {
        let message = format!("corrupt queue payload: {error}");
        KernelError::Storage(message)
    })
}
