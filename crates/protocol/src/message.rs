// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::id::MessageId;

/// 消息在会话里的角色。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    System,
    User,
    Assistant,
    Tool,
}

/// 模型发起的一次工具调用。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    pub arguments: Value,
}

/// 工具执行后回填给模型的结果。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ToolResult {
    pub call_id: String,
    pub name: String,
    pub content: String,
    pub is_error: bool,
}

/// 消息内容片段。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ContentPart {
    Text {
        text: String,
    },
    Reasoning {
        text: String,
    },
    File {
        uri: String,
        mime: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
    },
    ToolCall(ToolCall),
    ToolResult(ToolResult),
}

/// 会话时间线中的一条消息。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Message {
    pub id: MessageId,
    pub role: Role,
    pub parts: Vec<ContentPart>,
    /// 创建时间的 Unix 毫秒时间戳。
    pub created_at: i64,
    /// 消息级附加信息，例如 assistant 消息的 `stepTitle`。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata: Option<BTreeMap<String, Value>>,
}

/// 会话消息分页的排序方向。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MessageOrder {
    Asc,
    Desc,
}

/// `GET /api/session/:session_id/message` 的查询参数。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SessionMessagesQuery {
    /// 每页条数，缺省 50，允许 1..=200。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
    /// 首屏排序；不能与 `cursor` 同时提供。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order: Option<MessageOrder>,
    /// 上一页返回的不透明游标。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
    /// 按消息角色过滤。
    #[serde(rename = "type", default, skip_serializing_if = "Option::is_none")]
    pub role: Option<Role>,
    /// 省略推理与工具正文等重字段，仅返回可渲染的骨架。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<bool>,
}

/// 相邻页的游标；empty 页没有游标。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MessageCursor {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
}

/// `GET /api/session/:session_id/message` 的响应。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SessionMessagesResponse {
    pub data: Vec<Message>,
    pub cursor: MessageCursor,
}
