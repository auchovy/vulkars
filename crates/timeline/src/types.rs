// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 回答时间线（answer timeline）投影的输出类型。
//!
//! 这些类型对应 `packages/session-ui/src/answer/types.ts`，字段名保持线上的 camelCase
//! 形态；输出对象直接序列化即可交给前端消费。

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;

use crate::message::ToolPart;
use crate::shared::{Shared, SharedText};

/// 节点在分组树中的位置，外层在前。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GroupTree {
    Exchange,
    Input,
    Turn,
    Process,
}

/// 注入源的单个条目，例如一个指令文件。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ContextItem {
    pub name: String,
    pub chars: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<SharedText>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hash: Option<String>,
}

/// 一步执行前由服务端上报的注入来源。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ContextSource {
    pub key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer: Option<String>,
    pub chars: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<SharedText>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hash: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub items: Option<Vec<ContextItem>>,
}

/// 记忆结算条目；墓碑只带 `hash`，没有正文。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettledMemory {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<SharedText>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tags: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub topic: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hash: Option<String>,
}

/// 通知行的语义类型，用于前端选择本地化标题。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum NoticeKind {
    InstructionsUpdated,
    SystemReminder,
    Background,
    Memory,
    Context,
}

/// 后台任务唤醒报告的类型。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WakeSource {
    Shell,
    Subagent,
}

/// 后台任务唤醒报告的结局。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WakeOutcome {
    Completed,
    Error,
    Cancelled,
}

/// 后台完成报告，作为新片段的标题行展示。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WakeReport {
    pub source: WakeSource,
    pub outcome: WakeOutcome,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    pub output: String,
}

/// 上下文注入的变化类型。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ContextChange {
    Inject,
    Change,
}

/// 一行节点渲染的内容；渲染按 `kind` 分派，而不是按原始消息类型。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum NodePayload {
    Input {
        text: SharedText,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        files: Option<Vec<Value>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        agents: Option<Vec<Value>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        skills: Option<Vec<Value>>,
        created: i64,
    },
    Assistant {
        text: SharedText,
        streaming: bool,
    },
    Reasoning {
        text: SharedText,
        streaming: bool,
    },
    Tool {
        tool: Shared<ToolPart>,
    },
    Notice {
        text: SharedText,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        detail: Option<SharedText>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        notice: Option<NoticeKind>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        memories: Option<Vec<SettledMemory>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        wake: Option<WakeReport>,
    },
    Context {
        sources: Vec<ContextSource>,
        change: ContextChange,
    },
    Error {
        text: SharedText,
    },
    Retry {
        attempt: u32,
        text: SharedText,
    },
}

impl NodePayload {
    /// 返回 payload 的 `kind` 标签。
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Input { .. } => "input",
            Self::Assistant { .. } => "assistant",
            Self::Reasoning { .. } => "reasoning",
            Self::Tool { .. } => "tool",
            Self::Notice { .. } => "notice",
            Self::Context { .. } => "context",
            Self::Error { .. } => "error",
            Self::Retry { .. } => "retry",
        }
    }
}

/// 带稳定身份的一行渲染节点。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimelineNode {
    pub key: String,
    pub turn: usize,
    #[serde(rename = "messageID", default, skip_serializing_if = "Option::is_none")]
    pub message_id: Option<String>,
    #[serde(rename = "partID", default, skip_serializing_if = "Option::is_none")]
    pub part_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group_tree: Option<GroupTree>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hidden: Option<bool>,
    pub payload: NodePayload,
}

impl TimelineNode {
    /// 该行是否被投影标记为隐藏。
    pub fn is_hidden(&self) -> bool {
        self.hidden == Some(true)
    }
}

/// 过程行报告的工作类别，沿用 DSH 活动词汇。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ProcessActivity {
    #[serde(rename = "thinking")]
    Thinking,
    #[serde(rename = "read")]
    Read,
    #[serde(rename = "readImage")]
    ReadImage,
    #[serde(rename = "search")]
    Search,
    #[serde(rename = "edit")]
    Edit,
    #[serde(rename = "commands")]
    Commands,
    #[serde(rename = "code")]
    Code,
    #[serde(rename = "webSearch")]
    WebSearch,
    #[serde(rename = "webFetch")]
    WebFetch,
    #[serde(rename = "subagents")]
    Subagents,
    #[serde(rename = "plan")]
    Plan,
    #[serde(rename = "questions")]
    Questions,
    #[serde(rename = "context")]
    Context,
    #[serde(rename = "memory")]
    Memory,
    #[serde(rename = "tools")]
    Tools,
}

/// 工作类别及调用次数。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivityCount {
    pub kind: ProcessActivity,
    pub count: usize,
}

/// 分组正文的一项：单行，或连续相同步骤折叠成的一组。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum GroupItem {
    Row {
        key: String,
    },
    Repeat {
        key: String,
        activity: ProcessActivity,
        members: Vec<String>,
    },
}

/// 一轮中一段连续的过程行。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimelineGroup {
    pub key: String,
    pub turn: usize,
    pub members: Vec<String>,
    pub items: Vec<GroupItem>,
    pub closed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub counts: Vec<ActivityCount>,
    pub uncategorized: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub running: Option<ProcessActivity>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lead: Option<Shared<ToolPart>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub single: Option<String>,
    pub running_detail: String,
}

/// 时间线子项：分组或单个节点。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TimelineChild {
    Group { key: String },
    Node { key: String },
}

/// 时间线条目：顶层节点或可折叠的过程块。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TimelineEntry {
    Node {
        key: String,
    },
    Fold {
        turn: usize,
        key: String,
        children: Vec<TimelineChild>,
    },
}

/// 一轮的最终状态。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TurnStatus {
    Open,
    Closed,
    Stopped,
    Failed,
}

/// 一轮回答的元信息。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimelineTurn {
    pub turn: usize,
    pub status: TurnStatus,
    pub answer: Option<String>,
    pub has_process: bool,
    pub process_start: Option<String>,
    pub foldable: bool,
    pub answering: bool,
    pub interleaved: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_at: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub completed_at: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub elapsed_ms: Option<i64>,
}

/// 一轮中被修改的文件统计。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangedFile {
    pub path: String,
    pub additions: i64,
    pub deletions: i64,
}

/// 回答时间线的完整快照。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    pub entries: Shared<Vec<TimelineEntry>>,
    pub nodes: HashMap<String, Shared<TimelineNode>>,
    pub groups: HashMap<String, Shared<TimelineGroup>>,
    pub turns: HashMap<usize, TimelineTurn>,
    pub changes: HashMap<usize, Vec<ChangedFile>>,
}
