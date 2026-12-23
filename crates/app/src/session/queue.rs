// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 会话运行中队列的界面模型：对应 TS `session/composer/queue.ts`。
//!
//! 队列保存尚未投递的条目，与跨会话的收件箱待办页无关；这里只做投影与
//! 事件增量更新，真正的列表与修改请求仍由 runtime 负责。

use protocol::id::{MessageId, SessionId};
use protocol::queue::{QueueDelivery, QueueInfo, QueueItem};

/// 队列中的一行。
#[derive(Clone, Debug, PartialEq)]
pub struct QueueRow {
    pub id: MessageId,
    pub item: QueueItem,
}

impl QueueRow {
    pub fn from_info(info: QueueInfo) -> Self {
        Self {
            id: info.id,
            item: info.item,
        }
    }

    pub fn delivery(&self) -> QueueDelivery {
        self.item.delivery()
    }

    pub fn set_delivery(&mut self, delivery: QueueDelivery) {
        self.item = match self.item.clone() {
            QueueItem::User { payload, .. } => QueueItem::User { payload, delivery },
            QueueItem::Synthetic { payload, .. } => QueueItem::Synthetic { payload, delivery },
            QueueItem::Compaction { payload, .. } => QueueItem::Compaction { payload, delivery },
            QueueItem::Move { payload, .. } => QueueItem::Move { payload, delivery },
        };
    }

    /// 条目在列表里显示的摘要文本。
    pub fn text(&self) -> String {
        match &self.item {
            QueueItem::User { payload, .. } => {
                let text = payload.text.trim();
                if !text.is_empty() {
                    return text.to_owned();
                }
                match payload.files.as_ref().map(Vec::len).unwrap_or(0) {
                    0 => "（空消息）".to_owned(),
                    count => format!("附件 ×{count}"),
                }
            }
            QueueItem::Synthetic { payload, .. } => {
                let text = payload.text.trim();
                if !text.is_empty() {
                    return text.to_owned();
                }
                payload
                    .description
                    .clone()
                    .unwrap_or_else(|| "合成消息".to_owned())
            }
            QueueItem::Compaction { .. } => "压缩上下文".to_owned(),
            QueueItem::Move { payload, .. } => format!("移动到项目 {}", payload.project_id),
        }
    }

    pub fn kind_label(&self) -> &'static str {
        match self.item {
            QueueItem::User { .. } => "消息",
            QueueItem::Synthetic { .. } => "合成",
            QueueItem::Compaction { .. } => "压缩",
            QueueItem::Move { .. } => "移动",
        }
    }

    pub fn delivery_label(&self) -> &'static str {
        match self.delivery() {
            QueueDelivery::Steer => "引导",
            QueueDelivery::Kinbox => "等待",
        }
    }
}

/// 把服务端返回的队列列表转换成界面模型。
pub fn rows(items: Vec<QueueInfo>, session_id: &SessionId) -> Vec<QueueRow> {
    items
        .into_iter()
        .filter(|info| &info.session_id == session_id)
        .map(QueueRow::from_info)
        .collect()
}

/// 队列条目当前可执行的投递切换；只有用户输入允许在等待与引导之间切换。
pub fn toggle_delivery(row: &QueueRow) -> Option<QueueDelivery> {
    if !matches!(row.item, QueueItem::User { .. }) {
        return None;
    }
    match row.delivery() {
        QueueDelivery::Kinbox => Some(QueueDelivery::Steer),
        QueueDelivery::Steer => Some(QueueDelivery::Kinbox),
    }
}
