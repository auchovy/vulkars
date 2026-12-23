// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 会话运行中等待队列：尚未投递给会话执行的任务条目。
//!
//! 队列与会话待办「收件箱」（`inbox`）是两套概念：收件箱是跨会话的待办事项
//! 页面，队列是单个会话在回合进行中积压的用户输入与压缩请求。

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::id::{MessageId, SessionId};

/// 输入投递方式；`kinbox` 是协议里的原始拼写，语义为“回合结束后再投递”。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QueueDelivery {
    Steer,
    Kinbox,
}

impl QueueDelivery {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Steer => "steer",
            Self::Kinbox => "kinbox",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "steer" => Some(Self::Steer),
            "kinbox" => Some(Self::Kinbox),
            _ => None,
        }
    }
}

/// 用户提示词载荷。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct UserPayload {
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub files: Option<Vec<Value>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agents: Option<Vec<Value>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skills: Option<Vec<Value>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata: Option<BTreeMap<String, Value>>,
}

/// 合成消息载荷。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SyntheticPayload {
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata: Option<BTreeMap<String, Value>>,
}

/// 压缩请求载荷（空对象）。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompactionPayload {}

/// 移动会话载荷。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MovePayload {
    #[serde(rename = "projectID")]
    pub project_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subpath: Option<String>,
}

/// 队列条目内容；序列化后按 `type` 标记的联合。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum QueueItem {
    User {
        payload: UserPayload,
        delivery: QueueDelivery,
    },
    Synthetic {
        payload: SyntheticPayload,
        delivery: QueueDelivery,
    },
    Compaction {
        payload: CompactionPayload,
        delivery: QueueDelivery,
    },
    Move {
        payload: MovePayload,
        delivery: QueueDelivery,
    },
}

impl QueueItem {
    pub fn kind(&self) -> &'static str {
        match self {
            Self::User { .. } => "user",
            Self::Synthetic { .. } => "synthetic",
            Self::Compaction { .. } => "compaction",
            Self::Move { .. } => "move",
        }
    }

    pub fn delivery(&self) -> QueueDelivery {
        match self {
            Self::User { delivery, .. }
            | Self::Synthetic { delivery, .. }
            | Self::Compaction { delivery, .. }
            | Self::Move { delivery, .. } => *delivery,
        }
    }
}

/// 条目入队时间。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueueTime {
    pub created: i64,
}

/// 一条尚未投递的队列条目。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct QueueInfo {
    pub id: MessageId,
    #[serde(rename = "sessionID")]
    pub session_id: SessionId,
    pub time: QueueTime,
    #[serde(flatten)]
    pub item: QueueItem,
}

/// 修改队列条目投递方式的请求。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueueUpdateRequest {
    pub delivery: QueueDelivery,
}
