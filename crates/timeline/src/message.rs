// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 对应 `@vulkara/schema` 的 `SessionMessage.Info` 输入模型。
//!
//! 这里只保留时间线投影需要的字段，metadata、工具内容和附件仍以 JSON 值原样承载，
//! 以便调用方直接反序列化服务端返回的消息窗口。

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::shared::{Shared, SharedText};

/// 会话消息携带的扩展元数据；缺省时视为没有元数据。
pub type Metadata = Map<String, Value>;

/// 会话消息共有的基础字段。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MessageBase {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Metadata>,
    pub time: MessageTime,
}

/// 消息时间；`created` 为 Unix 毫秒，部分消息还记录流结束和完成时间。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MessageTime {
    pub created: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub streamed: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub completed: Option<i64>,
}

/// 模型引用。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelRef {
    pub id: String,
    #[serde(rename = "providerID")]
    pub provider_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variant: Option<String>,
}

/// 结构化会话错误。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SessionError {
    #[serde(rename = "type")]
    pub kind: String,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub response: Option<ErrorResponse>,
    #[serde(
        rename = "retryAfterMs",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub retry_after_ms: Option<i64>,
}

/// 错误响应体，用于从预算限制的响应中读取重置时间。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErrorResponse {
    pub body: String,
}

/// 工具调用的时间记录。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolTime {
    pub created: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ran: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub completed: Option<i64>,
}

/// 推理片段的时间记录。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartTime {
    pub created: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub completed: Option<i64>,
}

/// 工具执行状态。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum ToolState {
    Streaming {
        input: String,
    },
    Running {
        input: Map<String, Value>,
        #[serde(default)]
        metadata: Map<String, Value>,
    },
    Completed {
        input: Map<String, Value>,
        content: Vec<Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        metadata: Option<Map<String, Value>>,
    },
    Error {
        input: Map<String, Value>,
        error: SessionError,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        content: Option<Vec<Value>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        metadata: Option<Map<String, Value>>,
    },
}

impl ToolState {
    /// 状态标签，与线上协议的 `status` 字段一致。
    pub fn status(&self) -> &'static str {
        match self {
            Self::Streaming { .. } => "streaming",
            Self::Running { .. } => "running",
            Self::Completed { .. } => "completed",
            Self::Error { .. } => "error",
        }
    }

    /// 工具当前携带的元数据；没有或流式状态时返回 `None`。
    pub fn metadata(&self) -> Option<&Map<String, Value>> {
        match self {
            Self::Streaming { .. } => None,
            Self::Running { metadata, .. } => Some(metadata),
            Self::Completed { metadata, .. } => metadata.as_ref(),
            Self::Error { metadata, .. } => metadata.as_ref(),
        }
    }

    /// 工具结果的文本/文件片段列表。
    pub fn content(&self) -> Option<&[Value]> {
        match self {
            Self::Completed { content, .. } => Some(content),
            Self::Error { content, .. } => content.as_deref(),
            _ => None,
        }
    }
}

/// 一次工具调用片段。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ToolPart {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub executed: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub native: Option<Value>,
    pub state: ToolState,
    pub time: ToolTime,
    /// 工具片段修订号；渲染缓存据此判断内容是否重新变化。
    #[serde(skip)]
    pub version: u64,
}

/// 助手消息的内容片段。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AssistantContent {
    Text {
        text: SharedText,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        native: Option<Value>,
    },
    Reasoning {
        text: SharedText,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        native: Option<Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        time: Option<PartTime>,
    },
    Tool(Shared<ToolPart>),
}

/// 代码模式脚本中的一次嵌套调用。
#[derive(Clone, Debug, PartialEq)]
pub struct ExecuteToolCall {
    pub tool: String,
    pub status: ExecuteCallStatus,
    pub input: Option<Map<String, Value>>,
    pub output: Option<Value>,
}

/// 代码模式嵌套调用的状态。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExecuteCallStatus {
    Running,
    Completed,
    Error,
}

/// 助手消息记录的文件变更状态。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FileDiffStatus {
    Added,
    Deleted,
    Modified,
}

/// 助手消息记录的文件变更统计。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileDiffSummary {
    pub file: String,
    pub status: FileDiffStatus,
    pub additions: i64,
    pub deletions: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub binary: Option<bool>,
}

/// 一步执行结束后的文件快照信息。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MessageSnapshot {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub files: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stats: Option<Vec<FileDiffSummary>>,
}

/// 重试计划。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AssistantRetry {
    pub attempt: u32,
    pub at: i64,
    pub error: SessionError,
}

/// 壳体/子代理唤醒结果的状态值。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ShellStatus {
    Running,
    Exited,
    Timeout,
    Killed,
}

/// 压缩原因。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CompactionReason {
    Auto,
    Manual,
}

/// 压缩状态。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CompactionStatus {
    Running,
    Completed,
    Failed,
}

/// 一轮执行结束时记录的结果。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum IdleOutcome {
    Succeeded,
    Failed,
    Interrupted,
}

/// 会话实时状态类型。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SessionStatusKind {
    Idle,
    Busy,
    Retry,
}

/// 会话实时状态；额外字段（如重试信息）保留但不参与投影。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SessionStatus {
    #[serde(rename = "type")]
    pub kind: SessionStatusKind,
}

/// 选择代理或模型后产生的切换消息。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AgentSwitched {
    #[serde(flatten)]
    pub base: MessageBase,
    pub agent: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous: Option<String>,
}

/// 模型切换消息。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ModelSwitched {
    #[serde(flatten)]
    pub base: MessageBase,
    pub model: ModelRef,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous: Option<ModelRef>,
}

/// 位置切换消息。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LocationSwitched {
    #[serde(flatten)]
    pub base: MessageBase,
    pub location: Value,
    #[serde(rename = "projectID", default, skip_serializing_if = "Option::is_none")]
    pub project_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subpath: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous: Option<Value>,
}

/// 用户输入的提示消息。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UserMessage {
    #[serde(flatten)]
    pub base: MessageBase,
    pub text: SharedText,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub files: Option<Vec<Value>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agents: Option<Vec<Value>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skills: Option<Vec<Value>>,
}

/// 注入给模型的合成消息。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SyntheticMessage {
    #[serde(flatten)]
    pub base: MessageBase,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// 系统消息。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SystemMessage {
    #[serde(flatten)]
    pub base: MessageBase,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// 技能注入消息。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SkillMessage {
    #[serde(flatten)]
    pub base: MessageBase,
    pub skill: String,
    pub name: String,
    pub text: String,
}

/// 壳体命令消息。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ShellMessage {
    #[serde(flatten)]
    pub base: MessageBase,
    #[serde(rename = "shellID")]
    pub shell_id: String,
    pub command: String,
    pub status: ShellStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<Value>,
}

/// 助手消息。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AssistantMessage {
    #[serde(flatten)]
    pub base: MessageBase,
    pub agent: String,
    pub model: ModelRef,
    pub content: Vec<AssistantContent>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snapshot: Option<MessageSnapshot>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finish: Option<String>,
    #[serde(rename = "rawFinish", default, skip_serializing_if = "Option::is_none")]
    pub raw_finish: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub native: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tokens: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<SessionError>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retry: Option<AssistantRetry>,
}

/// 上下文压缩消息。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CompactionMessage {
    #[serde(flatten)]
    pub base: MessageBase,
    pub status: CompactionStatus,
    pub reason: CompactionReason,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<ModelRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub native: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<SessionError>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tokens: Option<Value>,
}

/// 一轮执行结束的 idle 标记。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct IdleMessage {
    #[serde(flatten)]
    pub base: MessageBase,
    pub outcome: IdleOutcome,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<SessionError>,
}

/// 会话消息联合体，与线上 `type` 标签一致。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum SessionMessageInfo {
    AgentSwitched(AgentSwitched),
    ModelSwitched(ModelSwitched),
    LocationSwitched(LocationSwitched),
    User(UserMessage),
    Synthetic(SyntheticMessage),
    System(SystemMessage),
    Skill(SkillMessage),
    Shell(ShellMessage),
    Assistant(AssistantMessage),
    Compaction(CompactionMessage),
    Idle(IdleMessage),
}

impl SessionMessageInfo {
    /// 消息共享的基础字段。
    pub fn base(&self) -> &MessageBase {
        match self {
            Self::AgentSwitched(message) => &message.base,
            Self::ModelSwitched(message) => &message.base,
            Self::LocationSwitched(message) => &message.base,
            Self::User(message) => &message.base,
            Self::Synthetic(message) => &message.base,
            Self::System(message) => &message.base,
            Self::Skill(message) => &message.base,
            Self::Shell(message) => &message.base,
            Self::Assistant(message) => &message.base,
            Self::Compaction(message) => &message.base,
            Self::Idle(message) => &message.base,
        }
    }

    /// 消息 ID。
    pub fn id(&self) -> &str {
        &self.base().id
    }

    /// 扩展元数据。
    pub fn metadata(&self) -> Option<&Metadata> {
        self.base().metadata.as_ref()
    }

    /// 消息时间。
    pub fn time(&self) -> &MessageTime {
        &self.base().time
    }

    /// 用户消息视图。
    pub fn as_user(&self) -> Option<&UserMessage> {
        match self {
            Self::User(message) => Some(message),
            _ => None,
        }
    }

    /// 助手消息视图。
    pub fn as_assistant(&self) -> Option<&AssistantMessage> {
        match self {
            Self::Assistant(message) => Some(message),
            _ => None,
        }
    }

    /// 合成消息视图。
    pub fn as_synthetic(&self) -> Option<&SyntheticMessage> {
        match self {
            Self::Synthetic(message) => Some(message),
            _ => None,
        }
    }

    /// 壳体消息视图。
    pub fn as_shell(&self) -> Option<&ShellMessage> {
        match self {
            Self::Shell(message) => Some(message),
            _ => None,
        }
    }

    /// idle 标记视图。
    pub fn as_idle(&self) -> Option<&IdleMessage> {
        match self {
            Self::Idle(message) => Some(message),
            _ => None,
        }
    }

    /// 压缩消息视图。
    pub fn as_compaction(&self) -> Option<&CompactionMessage> {
        match self {
            Self::Compaction(message) => Some(message),
            _ => None,
        }
    }
}
