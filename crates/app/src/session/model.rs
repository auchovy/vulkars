// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 会话状态与时间线模型（对应 `packages/app/src/session/model.ts`、
//! `timeline/projection.ts` 与 `timeline/working-step.ts`）。
//!
//! 所有来自内核的 [`Event`] 都在 [`SessionModel::apply`] 中收敛成可渲染的时间线；
//! 这里不依赖 GPUI，状态机与推导逻辑都可以直接单测。

use serde_json::Value;

use protocol::error::SessionError;
use protocol::event::{Event, ExecutionInterruptReason};
use protocol::id::{MessageId, SessionId, TurnId};
use protocol::message::{ContentPart, Message, Role, ToolResult};
use protocol::model::{FinishReason, ModelSelection, TokenUsage};
use protocol::permission::PermissionRequest;
use protocol::session::{SessionInfo, SessionSnapshot, SessionStatus};

/// 会话执行的粗粒度阶段，对应 TS 的 `SessionStatus` 与执行事件。
#[derive(Clone, Debug, PartialEq)]
pub enum ExecutionState {
    Idle,
    Running,
    Succeeded,
    Failed(SessionError),
    Interrupted(ExecutionInterruptReason),
}

impl ExecutionState {
    pub fn is_running(&self) -> bool {
        matches!(self, Self::Running)
    }
}

/// 等待重试的回合信息，对应 `SessionStatus::Retry` 与 `session.retry.scheduled`。
#[derive(Clone, Debug, PartialEq)]
pub struct RetryState {
    pub message_id: MessageId,
    pub attempt: u32,
    pub at: u64,
    pub error: SessionError,
}

/// 一个回合中一次模型步骤的元信息。
#[derive(Clone, Debug, PartialEq)]
pub struct StepInfo {
    pub agent: String,
    pub model: ModelSelection,
    pub started: u64,
    pub finished: Option<FinishReason>,
    pub raw_finish: Option<String>,
    pub tokens: Option<TokenUsage>,
    pub error: Option<SessionError>,
}

/// 时间线里的消息。助手消息在流式阶段可能早于 `session.message.appended` 出现。
#[derive(Clone, Debug, PartialEq)]
pub struct TimelineMessage {
    pub id: MessageId,
    pub role: Role,
    pub created_at: i64,
    pub parts: Vec<MessagePart>,
    pub step: Option<StepInfo>,
    /// 消息级步骤标题，对应 `metadata.stepTitle`。
    pub step_title: Option<String>,
    /// 仍有内容在流式输出。
    pub streaming: bool,
}

impl TimelineMessage {
    pub fn text(&self) -> String {
        self.parts
            .iter()
            .filter_map(|part| match part {
                MessagePart::Text(text) => Some(text.text.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub fn is_user(&self) -> bool {
        self.role == Role::User
    }
}

/// 消息内容片段。
#[derive(Clone, Debug, PartialEq)]
pub enum MessagePart {
    Text(TextPart),
    Reasoning(ReasoningPart),
    Tool(ToolPart),
    File(FilePart),
}

#[derive(Clone, Debug, PartialEq)]
pub struct TextPart {
    /// 对应 `session.text.*` 的 `ordinal`。
    pub ordinal: u32,
    pub text: String,
    pub step_title: Option<String>,
    pub streaming: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ReasoningPart {
    /// 对应 `session.reasoning.*` 的 `ordinal`。
    pub ordinal: u32,
    pub text: String,
    pub streaming: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FilePart {
    pub uri: String,
    pub mime: String,
    pub name: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ToolPart {
    pub id: String,
    pub name: String,
    pub status: ToolStatus,
    /// 事件里的 `executed` 标记：工具是否已真正执行。
    pub executed: bool,
}

impl ToolPart {
    pub fn is_running(&self) -> bool {
        matches!(
            self.status,
            ToolStatus::Inputting(_) | ToolStatus::Running(_)
        )
    }

    pub fn failed(&self) -> bool {
        matches!(self.status, ToolStatus::Failed { .. })
    }
}

/// 单次工具调用的生命周期。
#[derive(Clone, Debug, PartialEq)]
pub enum ToolStatus {
    /// 参数文本仍在流式生成（`session.tool.input.*`）。
    Inputting(String),
    /// 已发起调用，等待结果（`session.tool.called` / 旧版 `session.tool.started`）。
    Running(Value),
    Succeeded {
        input: Value,
        output: String,
    },
    Failed {
        input: Value,
        error: SessionError,
    },
}

impl ToolStatus {
    pub fn input(&self) -> Option<&Value> {
        match self {
            Self::Inputting(_) => None,
            Self::Running(input) | Self::Succeeded { input, .. } | Self::Failed { input, .. } => {
                Some(input)
            }
        }
    }

    pub fn output(&self) -> Option<&str> {
        match self {
            Self::Succeeded { output, .. } => Some(output),
            _ => None,
        }
    }

    pub fn error(&self) -> Option<&SessionError> {
        match self {
            Self::Failed { error, .. } => Some(error),
            _ => None,
        }
    }

    pub fn is_terminal(&self) -> bool {
        matches!(self, Self::Succeeded { .. } | Self::Failed { .. })
    }
}

/// 当前正在进行的步骤类型（对应 TS `WorkingStep["kind"]`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkingStepKind {
    Thinking,
    Command,
    Read,
    Edit,
    Search,
    List,
    Browse,
    WebSearch,
    Subagent,
    Skill,
    Tool,
}

impl WorkingStepKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Thinking => "思考中",
            Self::Command => "运行命令",
            Self::Read => "读取文件",
            Self::Edit => "修改文件",
            Self::Search => "搜索",
            Self::List => "列出文件",
            Self::Browse => "浏览网页",
            Self::WebSearch => "网页搜索",
            Self::Subagent => "子代理",
            Self::Skill => "技能",
            Self::Tool => "工具",
        }
    }
}

/// 时间线底部展示的当前工作步骤。
#[derive(Clone, Debug, PartialEq)]
pub struct WorkingStep {
    pub id: String,
    pub kind: WorkingStepKind,
    pub label: Option<String>,
    pub detail: Option<String>,
    pub path: Option<String>,
    pub file: Option<String>,
    pub extra_files: usize,
    pub running: bool,
}

/// 会话模型：一份会话的完整可渲染状态。
#[derive(Clone, Debug)]
pub struct SessionModel {
    session_id: Option<SessionId>,
    pub info: Option<SessionInfo>,
    pub status: SessionStatus,
    pub execution: ExecutionState,
    pub messages: Vec<TimelineMessage>,
    pub permissions: Vec<PermissionRequest>,
    pub retry: Option<RetryState>,
    /// 已完成步骤累计的 token 用量。
    pub usage: TokenUsage,
    /// `session.turn.completed` 携带的回合用量。
    pub turn_usage: Option<TokenUsage>,
    pub revert_message_id: Option<MessageId>,
    /// 清屏时间屏障：早于该时间创建的消息不再显示（对应 TS `clearedAt`）。
    pub cleared_at: Option<i64>,
    active_turn: Option<TurnId>,
    /// 模型修订号：每次事件或可见性变更递增，供视图缓存投影结果。
    revision: u64,
}

impl SessionModel {
    pub fn new() -> Self {
        Self {
            session_id: None,
            info: None,
            status: SessionStatus::Idle,
            execution: ExecutionState::Idle,
            messages: Vec::new(),
            permissions: Vec::new(),
            retry: None,
            usage: TokenUsage::default(),
            turn_usage: None,
            revert_message_id: None,
            cleared_at: None,
            active_turn: None,
            revision: 0,
        }
    }

    pub fn for_session(session_id: SessionId) -> Self {
        let mut model = Self::new();
        model.session_id = Some(session_id);
        model
    }

    pub fn from_snapshot(snapshot: &SessionSnapshot) -> Self {
        let mut model = Self::for_session(snapshot.session.id.clone());
        model.info = Some(snapshot.session.clone());
        for message in &snapshot.messages {
            model.apply_message(message);
        }
        model.finish_streaming();
        model
    }

    /// 模型修订号；视图据此判断是否需要重算投影。
    pub fn revision(&self) -> u64 {
        self.revision
    }

    fn bump_revision(&mut self) {
        self.revision = self.revision.wrapping_add(1);
    }

    pub fn session_id(&self) -> Option<&SessionId> {
        self.session_id.as_ref()
    }

    pub fn set_session_id(&mut self, session_id: SessionId) {
        self.session_id = Some(session_id);
    }

    pub fn pending_permissions(&self) -> &[PermissionRequest] {
        &self.permissions
    }

    /// 清屏屏障之后仍可见的消息。
    pub fn visible_messages(&self) -> impl DoubleEndedIterator<Item = &TimelineMessage> {
        self.messages
            .iter()
            .filter(move |message| self.is_visible(message))
    }

    /// 可用于回退/分叉的用户消息；回退点之后的消息不计入（对应 TS `selectVisibleSessionUserMessages`）。
    pub fn visible_user_messages(&self) -> impl DoubleEndedIterator<Item = &TimelineMessage> {
        self.visible_messages().filter(|message| {
            message.is_user()
                && self
                    .revert_message_id
                    .as_ref()
                    .is_none_or(|revert| message.id.as_str() < revert.as_str())
        })
    }

    pub fn has_visible_messages(&self) -> bool {
        self.visible_messages().next().is_some()
    }

    pub fn is_busy(&self) -> bool {
        matches!(
            self.status,
            SessionStatus::Busy | SessionStatus::Retry { .. }
        )
    }

    pub fn is_pinned_source(&self) -> bool {
        false
    }

    /// 清屏：只设置本地屏障，不改动服务端记录。
    pub fn clear_screen(&mut self) {
        let latest = self.messages.iter().map(|message| message.created_at).max();
        if let Some(latest) = latest {
            self.cleared_at = Some(latest.saturating_add(1));
        }
        self.bump_revision();
    }

    pub fn set_revert(&mut self, message_id: Option<MessageId>) {
        self.revert_message_id = message_id;
        self.bump_revision();
    }

    /// 应用一条内核事件。来自其他会话的事件会被忽略；首个带会话标识的事件会确定归属。
    pub fn apply(&mut self, event: &Event) {
        self.bump_revision();
        match event {
            Event::SessionCreated { session } => {
                if let Some(current) = &self.session_id {
                    if current != &session.id {
                        return;
                    }
                }
                self.session_id = Some(session.id.clone());
                self.info = Some(session.clone());
            }
            Event::MessageAppended {
                session_id,
                message,
            } => {
                if !self.accept_session(session_id) {
                    return;
                }
                self.apply_message(message);
            }
            Event::TurnStarted {
                session_id,
                turn_id,
            } => {
                if !self.accept_session(session_id) {
                    return;
                }
                self.active_turn = Some(turn_id.clone());
                self.mark_running();
            }
            Event::AssistantDelta {
                session_id,
                turn_id,
                text,
            } => {
                if !self.accept_session(session_id) {
                    return;
                }
                self.mark_running();
                let index = self.active_assistant(turn_id);
                let message = &mut self.messages[index];
                message.streaming = true;
                append_text_delta(message, text);
            }
            Event::ToolStarted {
                session_id,
                turn_id,
                call_id,
                name,
                arguments,
            } => {
                if !self.accept_session(session_id) {
                    return;
                }
                self.mark_running();
                let index = self.active_assistant(turn_id);
                let message = &mut self.messages[index];
                message.streaming = true;
                let tool = tool_part_mut(message, call_id, name);
                if !tool.status.is_terminal() {
                    tool.status = ToolStatus::Running(arguments.clone());
                }
            }
            Event::ToolCompleted {
                session_id,
                turn_id,
                call_id,
                output,
                is_error,
            } => {
                if !self.accept_session(session_id) {
                    return;
                }
                let index = self.active_assistant(turn_id);
                let message = &mut self.messages[index];
                let tool = tool_part_mut(message, call_id, "");
                let input = tool.status.input().cloned().unwrap_or(Value::Null);
                tool.status = if *is_error {
                    ToolStatus::Failed {
                        input,
                        error: SessionError {
                            kind: "tool_error".into(),
                            message: output.clone(),
                            status: None,
                            response: None,
                            retry_after_ms: None,
                        },
                    }
                } else {
                    ToolStatus::Succeeded {
                        input,
                        output: output.clone(),
                    }
                };
            }
            Event::TurnCompleted {
                session_id,
                turn_id,
                usage,
            } => {
                if !self.accept_session(session_id) {
                    return;
                }
                if self.active_turn.as_ref() == Some(turn_id) {
                    self.active_turn = None;
                }
                self.turn_usage = *usage;
                self.mark_finished(ExecutionState::Succeeded);
            }
            Event::TurnFailed {
                session_id, error, ..
            } => {
                if !self.accept_session(session_id) {
                    return;
                }
                self.active_turn = None;
                self.mark_finished(ExecutionState::Failed(SessionError {
                    kind: "turn_error".into(),
                    message: error.clone(),
                    status: None,
                    response: None,
                    retry_after_ms: None,
                }));
            }
            Event::TurnCancelled { session_id, .. } => {
                if !self.accept_session(session_id) {
                    return;
                }
                self.active_turn = None;
                self.mark_finished(ExecutionState::Interrupted(ExecutionInterruptReason::User));
            }
            Event::ExecutionStarted { session_id } => {
                if !self.accept_session(session_id) {
                    return;
                }
                self.mark_running();
            }
            Event::ExecutionSucceeded { session_id } => {
                if !self.accept_session(session_id) {
                    return;
                }
                self.active_turn = None;
                self.mark_finished(ExecutionState::Succeeded);
            }
            Event::ExecutionFailed { session_id, error } => {
                if !self.accept_session(session_id) {
                    return;
                }
                self.active_turn = None;
                self.mark_finished(ExecutionState::Failed(error.clone()));
            }
            Event::ExecutionInterrupted { session_id, reason } => {
                if !self.accept_session(session_id) {
                    return;
                }
                self.active_turn = None;
                self.mark_finished(ExecutionState::Interrupted(*reason));
            }
            Event::StepStarted {
                session_id,
                assistant_message_id,
                agent,
                model,
                started,
            } => {
                if !self.accept_session(session_id) {
                    return;
                }
                self.mark_running();
                let index = self.ensure_assistant(assistant_message_id);
                let message = &mut self.messages[index];
                message.streaming = true;
                message.step = Some(StepInfo {
                    agent: agent.clone(),
                    model: model.clone(),
                    started: *started,
                    finished: None,
                    raw_finish: None,
                    tokens: None,
                    error: None,
                });
            }
            Event::StepEnded {
                session_id,
                assistant_message_id,
                finish,
                raw_finish,
                tokens,
            } => {
                if !self.accept_session(session_id) {
                    return;
                }
                let index = self.ensure_assistant(assistant_message_id);
                if let Some(step) = &mut self.messages[index].step {
                    step.finished = Some(*finish);
                    step.raw_finish = raw_finish.clone();
                    step.tokens = Some(*tokens);
                }
                self.usage.input_tokens =
                    self.usage.input_tokens.saturating_add(tokens.input_tokens);
                self.usage.output_tokens = self
                    .usage
                    .output_tokens
                    .saturating_add(tokens.output_tokens);
            }
            Event::StepFailed {
                session_id,
                assistant_message_id,
                error,
            } => {
                if !self.accept_session(session_id) {
                    return;
                }
                let index = self.ensure_assistant(assistant_message_id);
                let message = &mut self.messages[index];
                if let Some(step) = &mut message.step {
                    step.error = Some(error.clone());
                }
                stop_streaming(message);
                self.retry = None;
                self.status = SessionStatus::Idle;
                self.execution = ExecutionState::Failed(error.clone());
            }
            Event::TextStarted {
                session_id,
                assistant_message_id,
                ordinal,
            } => {
                if !self.accept_session(session_id) {
                    return;
                }
                self.mark_running();
                let index = self.ensure_assistant(assistant_message_id);
                let message = &mut self.messages[index];
                message.streaming = true;
                let part = text_part_mut(message, *ordinal);
                part.streaming = true;
            }
            Event::TextDelta {
                session_id,
                assistant_message_id,
                ordinal,
                delta,
                step_title,
            } => {
                if !self.accept_session(session_id) {
                    return;
                }
                self.mark_running();
                let index = self.ensure_assistant(assistant_message_id);
                let message = &mut self.messages[index];
                message.streaming = true;
                if let Some(title) = step_title {
                    message.step_title = Some(title.clone());
                }
                let part = text_part_mut(message, *ordinal);
                part.text.push_str(delta);
                if step_title.is_some() {
                    part.step_title = step_title.clone();
                }
                part.streaming = true;
            }
            Event::TextEnded {
                session_id,
                assistant_message_id,
                ordinal,
                text,
                step_title,
            } => {
                if !self.accept_session(session_id) {
                    return;
                }
                let index = self.ensure_assistant(assistant_message_id);
                let message = &mut self.messages[index];
                if let Some(title) = step_title {
                    message.step_title = Some(title.clone());
                }
                let part = text_part_mut(message, *ordinal);
                part.text = text.clone();
                if step_title.is_some() {
                    part.step_title = step_title.clone();
                }
                part.streaming = false;
            }
            Event::ReasoningStarted {
                session_id,
                assistant_message_id,
                ordinal,
            } => {
                if !self.accept_session(session_id) {
                    return;
                }
                self.mark_running();
                let index = self.ensure_assistant(assistant_message_id);
                let message = &mut self.messages[index];
                message.streaming = true;
                let part = reasoning_part_mut(message, *ordinal);
                part.streaming = true;
            }
            Event::ReasoningDelta {
                session_id,
                assistant_message_id,
                ordinal,
                delta,
            } => {
                if !self.accept_session(session_id) {
                    return;
                }
                self.mark_running();
                let index = self.ensure_assistant(assistant_message_id);
                let message = &mut self.messages[index];
                message.streaming = true;
                let part = reasoning_part_mut(message, *ordinal);
                part.text.push_str(delta);
                part.streaming = true;
            }
            Event::ReasoningEnded {
                session_id,
                assistant_message_id,
                ordinal,
                text,
            } => {
                if !self.accept_session(session_id) {
                    return;
                }
                let index = self.ensure_assistant(assistant_message_id);
                let message = &mut self.messages[index];
                let part = reasoning_part_mut(message, *ordinal);
                part.text = text.clone();
                part.streaming = false;
            }
            Event::ToolInputStarted {
                session_id,
                assistant_message_id,
                id,
                name,
            } => {
                if !self.accept_session(session_id) {
                    return;
                }
                self.mark_running();
                let index = self.ensure_assistant(assistant_message_id);
                let message = &mut self.messages[index];
                message.streaming = true;
                let tool = tool_part_mut(message, id, name);
                tool.name = name.clone();
                if !tool.status.is_terminal() && !matches!(tool.status, ToolStatus::Inputting(_)) {
                    tool.status = ToolStatus::Inputting(String::new());
                }
            }
            Event::ToolInputDelta {
                session_id,
                assistant_message_id,
                id,
                delta,
            } => {
                if !self.accept_session(session_id) {
                    return;
                }
                self.mark_running();
                let index = self.ensure_assistant(assistant_message_id);
                let message = &mut self.messages[index];
                message.streaming = true;
                let tool = tool_part_mut(message, id, "");
                if tool.status.is_terminal() {
                    return;
                }
                match &mut tool.status {
                    ToolStatus::Inputting(raw) => raw.push_str(delta),
                    _ => tool.status = ToolStatus::Inputting(delta.clone()),
                }
            }
            Event::ToolInputEnded {
                session_id,
                assistant_message_id,
                id,
                text,
            } => {
                if !self.accept_session(session_id) {
                    return;
                }
                let index = self.ensure_assistant(assistant_message_id);
                let message = &mut self.messages[index];
                let tool = tool_part_mut(message, id, "");
                if !tool.status.is_terminal() {
                    tool.status = ToolStatus::Inputting(text.clone());
                }
            }
            Event::ToolCalled {
                session_id,
                assistant_message_id,
                id,
                input,
                executed,
            } => {
                if !self.accept_session(session_id) {
                    return;
                }
                let index = self.ensure_assistant(assistant_message_id);
                let message = &mut self.messages[index];
                message.streaming = true;
                let tool = tool_part_mut(message, id, "");
                if !tool.status.is_terminal() {
                    tool.status = ToolStatus::Running(input.clone());
                }
                tool.executed = *executed;
            }
            Event::ToolSuccess {
                session_id,
                assistant_message_id,
                id,
                content,
                executed,
            } => {
                if !self.accept_session(session_id) {
                    return;
                }
                let index = self.ensure_assistant(assistant_message_id);
                let message = &mut self.messages[index];
                let tool = tool_part_mut(message, id, "");
                let input = tool.status.input().cloned().unwrap_or(Value::Null);
                tool.status = ToolStatus::Succeeded {
                    input,
                    output: content.clone(),
                };
                tool.executed = *executed;
            }
            Event::ToolFailed {
                session_id,
                assistant_message_id,
                id,
                error,
                executed,
            } => {
                if !self.accept_session(session_id) {
                    return;
                }
                let index = self.ensure_assistant(assistant_message_id);
                let message = &mut self.messages[index];
                let tool = tool_part_mut(message, id, "");
                let input = tool.status.input().cloned().unwrap_or(Value::Null);
                tool.status = ToolStatus::Failed {
                    input,
                    error: error.clone(),
                };
                tool.executed = *executed;
            }
            Event::RetryScheduled {
                session_id,
                assistant_message_id,
                attempt,
                at,
                error,
            } => {
                if !self.accept_session(session_id) {
                    return;
                }
                let _ = self.ensure_assistant(assistant_message_id);
                self.execution = ExecutionState::Running;
                self.status = SessionStatus::Retry {
                    attempt: *attempt,
                    message: error.message.clone(),
                    next: *at,
                    action: None,
                };
                self.retry = Some(RetryState {
                    message_id: assistant_message_id.clone(),
                    attempt: *attempt,
                    at: *at,
                    error: error.clone(),
                });
            }
            Event::PermissionRequested { request } => {
                if !self.accept_session(&request.session_id) {
                    return;
                }
                if let Some(existing) = self
                    .permissions
                    .iter_mut()
                    .find(|item| item.id == request.id)
                {
                    *existing = request.clone();
                } else {
                    self.permissions.push(request.clone());
                }
            }
            Event::PermissionResolved {
                session_id,
                request_id,
                ..
            } => {
                if !self.accept_session(session_id) {
                    return;
                }
                self.permissions.retain(|item| item.id != *request_id);
            }
            // 配置与凭据广播属于服务端设置面，不影响会话投影。
            Event::ConfigUpdated {}
            | Event::ProviderUpdated {}
            | Event::ModelUpdated {}
            | Event::CredentialUpdated {}
            | Event::CredentialSwitched { .. }
            | Event::IntegrationUpdated {}
            | Event::PluginUpdated {} => {}
        }
    }

    /// 当前工作步骤（对应 TS `buildWorkingStep`）。
    pub fn working_step(&self) -> Option<WorkingStep> {
        let message = self
            .visible_messages()
            .rev()
            .find(|message| message.role == Role::Assistant)?;
        let index = message.parts.len().saturating_sub(1);

        match message.parts.last() {
            Some(MessagePart::Reasoning(reasoning)) => Some(WorkingStep {
                id: format!("{}:thinking:{}", message.id, index),
                kind: WorkingStepKind::Thinking,
                label: None,
                detail: non_empty(reasoning.text.trim()).map(str::to_owned),
                path: None,
                file: None,
                extra_files: 0,
                running: reasoning.streaming,
            }),
            Some(MessagePart::Tool(tool)) => Some(working_step_from_tool(tool)),
            Some(MessagePart::Text(text)) if !text.text.trim().is_empty() => None,
            _ if message.streaming => Some(WorkingStep {
                id: format!("{}:thinking", message.id),
                kind: WorkingStepKind::Thinking,
                label: None,
                detail: None,
                path: None,
                file: None,
                extra_files: 0,
                running: true,
            }),
            _ => None,
        }
    }

    fn accept_session(&mut self, session_id: &SessionId) -> bool {
        match &self.session_id {
            None => {
                self.session_id = Some(session_id.clone());
                true
            }
            Some(current) => current == session_id,
        }
    }

    fn mark_running(&mut self) {
        self.execution = ExecutionState::Running;
        self.retry = None;
        self.status = SessionStatus::Busy;
    }

    fn mark_finished(&mut self, state: ExecutionState) {
        self.execution = state;
        self.retry = None;
        self.status = SessionStatus::Idle;
        self.finish_streaming();
    }

    fn finish_streaming(&mut self) {
        for message in &mut self.messages {
            stop_streaming(message);
        }
    }

    fn is_visible(&self, message: &TimelineMessage) -> bool {
        self.cleared_at
            .map_or(true, |cutoff| message.created_at > cutoff)
    }

    fn message_index(&self, id: &MessageId) -> Option<usize> {
        self.messages.iter().position(|message| &message.id == id)
    }

    fn ensure_assistant(&mut self, id: &MessageId) -> usize {
        if let Some(index) = self.message_index(id) {
            return index;
        }
        self.messages.push(TimelineMessage {
            id: id.clone(),
            role: Role::Assistant,
            created_at: 0,
            parts: Vec::new(),
            step: None,
            step_title: None,
            streaming: true,
        });
        self.messages.len() - 1
    }

    fn active_assistant(&mut self, turn_id: &TurnId) -> usize {
        if self.active_turn.as_ref() != Some(turn_id) {
            self.active_turn = Some(turn_id.clone());
        }
        let id = synthetic_message_id(turn_id);
        self.ensure_assistant(&id)
    }

    fn apply_message(&mut self, message: &Message) {
        if message.role == Role::Tool {
            self.apply_tool_message(message);
            return;
        }

        let index = match self.message_index(&message.id) {
            Some(index) => index,
            None => self.promote_or_push(message),
        };
        let entry = &mut self.messages[index];
        entry.role = message.role;
        if entry.created_at == 0 {
            entry.created_at = message.created_at;
        }
        if let Some(title) = message
            .metadata
            .as_ref()
            .and_then(|metadata| metadata.get("stepTitle"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|title| !title.is_empty())
        {
            entry.step_title = Some(title.to_owned());
        }
        self.merge_parts(index, message);
    }

    fn promote_or_push(&mut self, message: &Message) -> usize {
        if message.role == Role::Assistant {
            if let Some(turn_id) = &self.active_turn {
                let synthetic = synthetic_message_id(turn_id);
                if let Some(index) = self.message_index(&synthetic) {
                    let entry = &mut self.messages[index];
                    entry.id = message.id.clone();
                    entry.created_at = message.created_at;
                    return index;
                }
            }
        }
        self.messages.push(TimelineMessage {
            id: message.id.clone(),
            role: message.role,
            created_at: message.created_at,
            parts: Vec::new(),
            step: None,
            step_title: None,
            streaming: false,
        });
        self.messages.len() - 1
    }

    fn merge_parts(&mut self, index: usize, message: &Message) {
        let mut text_ordinal = 0u32;
        let mut reasoning_ordinal = 0u32;

        for part in &message.parts {
            match part {
                ContentPart::Text { text } => {
                    let entry = text_part_mut(&mut self.messages[index], text_ordinal);
                    entry.text = text.clone();
                    entry.streaming = false;
                    text_ordinal += 1;
                }
                ContentPart::Reasoning { text } => {
                    let entry = reasoning_part_mut(&mut self.messages[index], reasoning_ordinal);
                    entry.text = text.clone();
                    entry.streaming = false;
                    reasoning_ordinal += 1;
                }
                ContentPart::File { uri, mime, name } => {
                    let message = &mut self.messages[index];
                    let exists = message
                        .parts
                        .iter()
                        .any(|part| matches!(part, MessagePart::File(file) if &file.uri == uri));
                    if !exists {
                        message.parts.push(MessagePart::File(FilePart {
                            uri: uri.clone(),
                            mime: mime.clone(),
                            name: name.clone(),
                        }));
                    }
                }
                ContentPart::ToolCall(call) => {
                    let tool = tool_part_mut(&mut self.messages[index], &call.id, &call.name);
                    tool.name = call.name.clone();
                    if !tool.status.is_terminal() {
                        tool.status = ToolStatus::Running(call.arguments.clone());
                    }
                }
                ContentPart::ToolResult(result) => {
                    if !self.update_tool_result(Some(index), result) {
                        let tool =
                            tool_part_mut(&mut self.messages[index], &result.call_id, &result.name);
                        tool.status = result_status(result, Value::Null);
                    }
                }
            }
        }
    }

    fn apply_tool_message(&mut self, message: &Message) {
        let mut unmatched = Vec::new();
        for part in &message.parts {
            let ContentPart::ToolResult(result) = part else {
                continue;
            };
            if self.update_tool_result(None, result) {
                continue;
            }
            unmatched.push(MessagePart::Tool(ToolPart {
                id: result.call_id.clone(),
                name: result.name.clone(),
                status: result_status(result, Value::Null),
                executed: false,
            }));
        }

        if !unmatched.is_empty() {
            self.messages.push(TimelineMessage {
                id: message.id.clone(),
                role: Role::Tool,
                created_at: message.created_at,
                parts: unmatched,
                step: None,
                step_title: None,
                streaming: false,
            });
        }
    }

    fn update_tool_result(&mut self, preferred: Option<usize>, result: &ToolResult) -> bool {
        let found = preferred
            .and_then(|message_index| {
                self.find_tool_in_message(message_index, &result.call_id)
                    .map(|part_index| (message_index, part_index))
            })
            .or_else(|| self.find_tool_anywhere(&result.call_id));
        let Some((message_index, part_index)) = found else {
            return false;
        };
        let MessagePart::Tool(tool) = &mut self.messages[message_index].parts[part_index] else {
            return false;
        };
        if tool.name.is_empty() {
            tool.name = result.name.clone();
        }
        let input = tool.status.input().cloned().unwrap_or(Value::Null);
        tool.status = result_status(result, input);
        true
    }

    fn find_tool_in_message(&self, message_index: usize, tool_id: &str) -> Option<usize> {
        self.messages[message_index]
            .parts
            .iter()
            .position(|part| matches!(part, MessagePart::Tool(tool) if tool.id == tool_id))
    }

    fn find_tool_anywhere(&self, tool_id: &str) -> Option<(usize, usize)> {
        for (message_index, message) in self.messages.iter().enumerate().rev() {
            if let Some(part_index) = message
                .parts
                .iter()
                .position(|part| matches!(part, MessagePart::Tool(tool) if tool.id == tool_id))
            {
                return Some((message_index, part_index));
            }
        }
        None
    }
}

impl Default for SessionModel {
    fn default() -> Self {
        Self::new()
    }
}

/// 把耗时毫秒数格式化为中文时长（对应 TS `formatWorkingDuration`）。
pub fn format_working_duration(ms: u64) -> String {
    let total = ms / 1000;
    let hours = total / 3600;
    let minutes = (total / 60) % 60;
    let seconds = total % 60;

    if hours > 0 {
        return format!("{hours}时{minutes}分{seconds}秒");
    }
    if minutes > 0 {
        return format!("{minutes}分{seconds}秒");
    }
    format!("{seconds}秒")
}

fn synthetic_message_id(turn_id: &TurnId) -> MessageId {
    MessageId::new(format!("turn:{}", turn_id.as_str()))
}

fn stop_streaming(message: &mut TimelineMessage) {
    message.streaming = false;
    for part in &mut message.parts {
        match part {
            MessagePart::Text(text) => text.streaming = false,
            MessagePart::Reasoning(reasoning) => reasoning.streaming = false,
            _ => {}
        }
    }
}

fn append_text_delta(message: &mut TimelineMessage, delta: &str) {
    if let Some(MessagePart::Text(text)) = message.parts.last_mut() {
        if text.streaming {
            text.text.push_str(delta);
            return;
        }
    }
    let next = message
        .parts
        .iter()
        .filter_map(|part| match part {
            MessagePart::Text(text) => Some(text.ordinal + 1),
            _ => None,
        })
        .max()
        .unwrap_or(0);
    let part = text_part_mut(message, next);
    part.text.push_str(delta);
    part.streaming = true;
}

fn text_part_mut(message: &mut TimelineMessage, ordinal: u32) -> &mut TextPart {
    let index = match message
        .parts
        .iter()
        .position(|part| matches!(part, MessagePart::Text(text) if text.ordinal == ordinal))
    {
        Some(index) => index,
        None => {
            message.parts.push(MessagePart::Text(TextPart {
                ordinal,
                text: String::new(),
                step_title: None,
                streaming: true,
            }));
            message.parts.len() - 1
        }
    };
    match &mut message.parts[index] {
        MessagePart::Text(text) => text,
        _ => unreachable!("text part 索引必须指向文本片段"),
    }
}

fn reasoning_part_mut(message: &mut TimelineMessage, ordinal: u32) -> &mut ReasoningPart {
    let index = match message.parts.iter().position(
        |part| matches!(part, MessagePart::Reasoning(reasoning) if reasoning.ordinal == ordinal),
    ) {
        Some(index) => index,
        None => {
            message.parts.push(MessagePart::Reasoning(ReasoningPart {
                ordinal,
                text: String::new(),
                streaming: true,
            }));
            message.parts.len() - 1
        }
    };
    match &mut message.parts[index] {
        MessagePart::Reasoning(reasoning) => reasoning,
        _ => unreachable!("reasoning part 索引必须指向推理片段"),
    }
}

fn tool_part_mut<'a>(message: &'a mut TimelineMessage, id: &str, name: &str) -> &'a mut ToolPart {
    let index = match message
        .parts
        .iter()
        .position(|part| matches!(part, MessagePart::Tool(tool) if tool.id == id))
    {
        Some(index) => index,
        None => {
            message.parts.push(MessagePart::Tool(ToolPart {
                id: id.to_owned(),
                name: name.to_owned(),
                status: ToolStatus::Inputting(String::new()),
                executed: false,
            }));
            message.parts.len() - 1
        }
    };
    match &mut message.parts[index] {
        MessagePart::Tool(tool) => tool,
        _ => unreachable!("tool part 索引必须指向工具片段"),
    }
}

fn result_status(result: &ToolResult, input: Value) -> ToolStatus {
    if result.is_error {
        return ToolStatus::Failed {
            input,
            error: SessionError {
                kind: "tool_error".into(),
                message: result.content.clone(),
                status: None,
                response: None,
                retry_after_ms: None,
            },
        };
    }
    ToolStatus::Succeeded {
        input,
        output: result.content.clone(),
    }
}

fn working_step_from_tool(tool: &ToolPart) -> WorkingStep {
    let input = tool_input(tool);
    let kind = match tool.name.as_str() {
        "shell" | "execute" => WorkingStepKind::Command,
        "read" => WorkingStepKind::Read,
        "edit" | "write" | "patch" => WorkingStepKind::Edit,
        "glob" | "grep" => WorkingStepKind::Search,
        "list" => WorkingStepKind::List,
        "browser" | "webfetch" => WorkingStepKind::Browse,
        "websearch" => WorkingStepKind::WebSearch,
        "subagent" => WorkingStepKind::Subagent,
        "skill" => WorkingStepKind::Skill,
        _ => WorkingStepKind::Tool,
    };
    let detail = match kind {
        WorkingStepKind::Command => string_field(&input, "command"),
        WorkingStepKind::Search => string_field(&input, "pattern"),
        WorkingStepKind::WebSearch => string_field(&input, "query"),
        WorkingStepKind::Browse => string_field(&input, "url"),
        WorkingStepKind::Skill => {
            string_field(&input, "name").or_else(|| string_field(&input, "id"))
        }
        WorkingStepKind::Subagent => {
            string_field(&input, "description").or_else(|| string_field(&input, "agent"))
        }
        _ => None,
    };
    let path = string_field(&input, "path");
    let file = path
        .as_deref()
        .and_then(|value| value.rsplit(['/', '\\']).next())
        .map(str::to_owned);

    WorkingStep {
        id: tool.id.clone(),
        kind,
        label: (kind == WorkingStepKind::Tool).then(|| tool.name.clone()),
        detail,
        path,
        file,
        extra_files: 0,
        running: tool.is_running(),
    }
}

fn tool_input(tool: &ToolPart) -> Value {
    if let Some(input) = tool.status.input() {
        return input.clone();
    }
    match &tool.status {
        ToolStatus::Inputting(raw) => serde_json::from_str(raw).unwrap_or(Value::Null),
        _ => Value::Null,
    }
}

fn string_field(input: &Value, key: &str) -> Option<String> {
    input
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .and_then(non_empty)
        .map(str::to_owned)
}

fn non_empty(value: &str) -> Option<&str> {
    if value.is_empty() { None } else { Some(value) }
}
