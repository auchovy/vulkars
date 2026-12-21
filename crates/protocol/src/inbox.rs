// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 会话输入队列（对应 TS `SessionInbox`）：尚未投递给会话执行的任务条目。

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::id::{MessageId, SessionId};

/// 输入投递方式；`kinbox` 是 TS 协议里的原始拼写。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InboxDelivery {
    Steer,
    Kinbox,
}

impl InboxDelivery {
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

/// 压缩请求载荷（TS 为空对象）。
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

/// 输入队列条目内容；序列化后与 TS 按 `type` 标记的联合一致。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum InboxItem {
    User {
        payload: UserPayload,
        delivery: InboxDelivery,
    },
    Synthetic {
        payload: SyntheticPayload,
        delivery: InboxDelivery,
    },
    Compaction {
        payload: CompactionPayload,
        delivery: InboxDelivery,
    },
    Move {
        payload: MovePayload,
        delivery: InboxDelivery,
    },
}

impl InboxItem {
    pub fn kind(&self) -> &'static str {
        match self {
            Self::User { .. } => "user",
            Self::Synthetic { .. } => "synthetic",
            Self::Compaction { .. } => "compaction",
            Self::Move { .. } => "move",
        }
    }

    pub fn delivery(&self) -> InboxDelivery {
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
pub struct InboxTime {
    pub created: i64,
}

/// 一条尚未投递的输入队列条目。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InboxInfo {
    pub id: MessageId,
    #[serde(rename = "sessionID")]
    pub session_id: SessionId,
    pub time: InboxTime,
    #[serde(flatten)]
    pub item: InboxItem,
}

/// 修改待办条目投递方式的请求。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InboxUpdateRequest {
    pub delivery: InboxDelivery,
}
