// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use std::collections::BTreeMap;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use protocol::id::{MessageId, SessionId};
use protocol::message::{
    ContentPart, Message, MessageCursor, MessageOrder, Role, SessionMessagesQuery,
    SessionMessagesResponse, ToolCall, ToolResult,
};
use protocol::model::{ModelRef, TokenUsage};
use protocol::permission::PermissionRuleset;
use protocol::session::{SessionInfo, SessionStats};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::clock::now_millis;
use crate::error::KernelError;

const DEFAULT_PAGE_LIMIT: u32 = 50;
const MAX_PAGE_LIMIT: u32 = 200;
const SHORT_TEXT: usize = 240;
const SHORT_REASONING: usize = 800;
const MAX_ITEMS: usize = 24;
const MAX_KEYS: usize = 32;
const MAX_DEPTH: usize = 4;

/// 内核持有的会话状态：索引信息、完整时间线与阶段 3 的会话级配置。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Session {
    pub(crate) info: SessionInfo,
    pub(crate) messages: Vec<Message>,
    pub(crate) agent: Option<String>,
    pub(crate) model: Option<ModelRef>,
    pub(crate) prompt: Option<String>,
    pub(crate) metadata: Option<BTreeMap<String, Value>>,
    pub(crate) permissions: Option<PermissionRuleset>,
    pub(crate) pinned: bool,
    pub(crate) archived: bool,
}

impl Session {
    pub(crate) fn new(id: SessionId, title: Option<String>) -> Self {
        let now = now_millis();
        Self {
            info: SessionInfo {
                id,
                title,
                created_at: now,
                updated_at: now,
                archived: false,
                tokens: Some(TokenUsage::default()),
                stats: Some(SessionStats::default()),
            },
            messages: Vec::new(),
            agent: None,
            model: None,
            prompt: None,
            metadata: None,
            permissions: None,
            pinned: false,
            archived: false,
        }
    }

    pub(crate) fn append(&mut self, message: Message) {
        self.messages.push(message);
        self.info.updated_at = now_millis();
    }

    /// 会话累计 token 用量的可变引用；按需初始化以兼容旧数据。
    pub(crate) fn tokens_mut(&mut self) -> &mut TokenUsage {
        self.info.tokens.get_or_insert_default()
    }

    /// 会话运行时统计的可变引用；按需初始化以兼容旧数据。
    pub(crate) fn stats_mut(&mut self) -> &mut SessionStats {
        self.info.stats.get_or_insert_default()
    }

    /// 按 TS `session.messages` 的游标语义切分时间线：`cursor` 指向的锚点本身不重复返回，
    /// 过滤发生在分页之前，返回顺序始终与请求的排序一致。
    pub(crate) fn message_page(
        &self,
        query: &SessionMessagesQuery,
    ) -> Result<SessionMessagesResponse, KernelError> {
        let plan = MessagePagePlan::new(query)?;
        let Some((start, end)) = page_bounds(&self.messages, &plan.anchor_id, plan.effective)
        else {
            return Ok(SessionMessagesResponse::default());
        };
        let limit = plan.limit as usize;
        let slice = &self.messages[start..end];
        let messages: Vec<Message> = match plan.effective {
            MessageOrder::Asc => slice
                .iter()
                .filter(|message| plan.role.map_or(true, |role| message.role == role))
                .take(limit)
                .cloned()
                .collect(),
            MessageOrder::Desc => slice
                .iter()
                .rev()
                .filter(|message| plan.role.map_or(true, |role| message.role == role))
                .take(limit)
                .cloned()
                .collect(),
        };
        Ok(plan.finish(messages))
    }

    /// 最近一次压缩摘要的起点；没有压缩时返回 0。
    pub(crate) fn context_start(&self) -> usize {
        self.messages
            .iter()
            .rposition(|message| message.role == Role::System)
            .unwrap_or(0)
    }

    /// 压缩后的有效上下文消息：摘要 checkpoint 及之后的消息。
    ///
    /// 摘要 checkpoint 以 `System` 角色存储在时间线里，发给模型前转成 `User`，
    /// 与 TS 把 `<conversation-checkpoint>` 当作一条用户消息的约定一致。
    pub(crate) fn context_messages(&self) -> Vec<Message> {
        self.messages[self.context_start()..]
            .iter()
            .cloned()
            .map(|mut message| {
                if message.role == Role::System {
                    message.role = Role::User;
                }
                message
            })
            .collect()
    }

    /// 标题是否仍为未命名（无标题或精确根回退标题）。
    pub(crate) fn is_untitled(&self) -> bool {
        let Some(title) = &self.info.title else {
            return true;
        };
        let Some(rest) = title.strip_prefix("New session - ") else {
            return false;
        };
        rest.len() == 24 && rest.ends_with('Z') && rest.as_bytes().get(10) == Some(&b'T')
    }
}

/// 游标里记录的翻页方向。
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum PageDirection {
    Previous,
    Next,
}

/// 编码进游标的锚点、展示顺序与翻页方向。
#[derive(Debug, Serialize, Deserialize)]
struct PageCursor {
    id: String,
    order: MessageOrder,
    direction: PageDirection,
}

fn encode_cursor(id: &MessageId, order: MessageOrder, direction: PageDirection) -> String {
    let payload = PageCursor {
        id: id.as_str().to_owned(),
        order,
        direction,
    };
    let json = serde_json::to_string(&payload).unwrap_or_default();
    URL_SAFE_NO_PAD.encode(json)
}

fn decode_cursor(input: &str) -> Result<PageCursor, KernelError> {
    let bytes = URL_SAFE_NO_PAD
        .decode(input)
        .map_err(|_| invalid_cursor())?;
    serde_json::from_slice(&bytes).map_err(|_| invalid_cursor())
}

fn invalid_cursor() -> KernelError {
    KernelError::InvalidRequest("Invalid cursor".to_owned())
}

fn flip_order(order: MessageOrder) -> MessageOrder {
    match order {
        MessageOrder::Asc => MessageOrder::Desc,
        MessageOrder::Desc => MessageOrder::Asc,
    }
}

/// 解析后的分页请求；内存与 SQLite 实现共用同一套游标规则。
pub(crate) struct MessagePagePlan {
    pub(crate) limit: u32,
    pub(crate) role: Option<Role>,
    pub(crate) summary: bool,
    pub(crate) anchor_id: Option<String>,
    pub(crate) order: MessageOrder,
    /// 首次查询的存储顺序，游标里携带的是展示顺序。
    pub(crate) effective: MessageOrder,
    /// 反向页需要把结果翻回请求顺序。
    pub(crate) reverse: bool,
}

impl MessagePagePlan {
    pub(crate) fn new(query: &SessionMessagesQuery) -> Result<Self, KernelError> {
        let limit = query.limit.unwrap_or(DEFAULT_PAGE_LIMIT);
        if !(1..=MAX_PAGE_LIMIT).contains(&limit) {
            return Err(KernelError::InvalidRequest(format!(
                "limit must be between 1 and {MAX_PAGE_LIMIT}"
            )));
        }
        if query.cursor.is_some() && query.order.is_some() {
            return Err(KernelError::InvalidRequest(
                "Cursor cannot be combined with order".to_owned(),
            ));
        }
        let decoded = match &query.cursor {
            Some(cursor) => Some(decode_cursor(cursor)?),
            None => None,
        };
        let direction = decoded
            .as_ref()
            .map_or(PageDirection::Next, |cursor| cursor.direction);
        let order = decoded
            .as_ref()
            .map_or(query.order.unwrap_or(MessageOrder::Desc), |cursor| {
                cursor.order
            });
        let effective = if matches!(direction, PageDirection::Previous) {
            flip_order(order)
        } else {
            order
        };
        Ok(Self {
            limit,
            role: query.role,
            summary: query.summary.unwrap_or(false),
            anchor_id: decoded.map(|cursor| cursor.id),
            order,
            effective,
            reverse: matches!(direction, PageDirection::Previous),
        })
    }

    /// 按请求顺序整理结果、按需裁剪重字段并生成相邻页游标。
    pub(crate) fn finish(&self, mut messages: Vec<Message>) -> SessionMessagesResponse {
        if self.reverse {
            messages.reverse();
        }
        if self.summary {
            messages = messages.iter().map(summarize_message).collect();
        }
        let cursor = MessageCursor {
            previous: messages
                .first()
                .map(|message| encode_cursor(&message.id, self.order, PageDirection::Previous)),
            next: messages
                .last()
                .map(|message| encode_cursor(&message.id, self.order, PageDirection::Next)),
        };
        SessionMessagesResponse {
            data: messages,
            cursor,
        }
    }
}

/// 计算候选消息区间；游标锚点不在会话里时返回 `None`（空页）。
fn page_bounds(
    messages: &[Message],
    anchor_id: &Option<String>,
    order: MessageOrder,
) -> Option<(usize, usize)> {
    let Some(anchor_id) = anchor_id else {
        return Some((0, messages.len()));
    };
    let anchor = messages
        .iter()
        .position(|message| message.id.as_str() == anchor_id)?;
    match order {
        MessageOrder::Asc => Some((anchor + 1, messages.len())),
        MessageOrder::Desc => Some((0, anchor)),
    }
}

/// 裁掉推理正文与工具正文等重字段，对应 TS `summarizeMessages` 的轻量视图。
pub(crate) fn summarize_message(message: &Message) -> Message {
    let parts = message
        .parts
        .iter()
        .map(|part| match part {
            ContentPart::Reasoning { text } => ContentPart::Reasoning {
                text: truncate_text(text, SHORT_REASONING),
            },
            ContentPart::ToolCall(call) => ContentPart::ToolCall(ToolCall {
                id: call.id.clone(),
                name: call.name.clone(),
                arguments: shorten(&call.arguments, 0),
            }),
            ContentPart::ToolResult(result) => ContentPart::ToolResult(ToolResult {
                content: String::new(),
                ..result.clone()
            }),
            other => other.clone(),
        })
        .collect();
    Message {
        id: message.id.clone(),
        role: message.role,
        parts,
        created_at: message.created_at,
        metadata: message.metadata.clone(),
    }
}

fn truncate_text(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_owned();
    }
    let mut shortened: String = text.chars().take(limit).collect();
    shortened.push('…');
    shortened
}

fn shorten(value: &Value, depth: usize) -> Value {
    match value {
        Value::String(text) => Value::String(truncate_text(text, SHORT_TEXT)),
        Value::Array(items) => {
            if depth >= MAX_DEPTH {
                return Value::Array(Vec::new());
            }
            Value::Array(
                items
                    .iter()
                    .take(MAX_ITEMS)
                    .map(|item| shorten(item, depth + 1))
                    .collect(),
            )
        }
        Value::Object(map) => {
            if depth >= MAX_DEPTH {
                return Value::Object(serde_json::Map::new());
            }
            Value::Object(
                map.iter()
                    .take(MAX_KEYS)
                    .map(|(key, item)| {
                        let item = if key == "patch" && item.is_string() {
                            Value::String(String::new())
                        } else {
                            shorten(item, depth + 1)
                        };
                        (key.clone(), item)
                    })
                    .collect(),
            )
        }
        other => other.clone(),
    }
}
