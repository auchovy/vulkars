// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::SessionError;
use crate::form::{FormAnswer, FormInfo};
use crate::id::{CredentialId, FormId, MessageId, PermissionId, SessionId, TurnId};
use crate::message::Message;
use crate::model::{FinishReason, ModelSelection, TokenUsage};
use crate::permission::{PermissionReply, PermissionRequest};
use crate::queue::{QueueDelivery, QueueItem};
use crate::session::SessionInfo;

/// 执行被中断的原因（对应 TS `session.execution.interrupted.reason`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionInterruptReason {
    User,
    Shutdown,
    Superseded,
    Inactivity,
}

/// 内核向所有订阅者广播的事件。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum Event {
    #[serde(rename = "session.created")]
    SessionCreated { session: SessionInfo },
    #[serde(rename = "session.message.appended")]
    MessageAppended {
        session_id: SessionId,
        message: Message,
    },
    #[serde(rename = "session.turn.started")]
    TurnStarted {
        session_id: SessionId,
        turn_id: TurnId,
    },
    #[serde(rename = "session.assistant.delta")]
    AssistantDelta {
        session_id: SessionId,
        turn_id: TurnId,
        text: String,
    },
    #[serde(rename = "session.tool.started")]
    ToolStarted {
        session_id: SessionId,
        turn_id: TurnId,
        call_id: String,
        name: String,
        arguments: Value,
    },
    #[serde(rename = "session.tool.completed")]
    ToolCompleted {
        session_id: SessionId,
        turn_id: TurnId,
        call_id: String,
        output: String,
        is_error: bool,
    },
    #[serde(rename = "permission.requested")]
    PermissionRequested { request: PermissionRequest },
    #[serde(rename = "permission.resolved")]
    PermissionResolved {
        session_id: SessionId,
        request_id: PermissionId,
        reply: PermissionReply,
    },
    #[serde(rename = "form.created")]
    FormCreated { form: FormInfo },
    #[serde(rename = "form.replied")]
    FormReplied {
        id: FormId,
        #[serde(rename = "sessionID")]
        session_id: SessionId,
        answer: FormAnswer,
    },
    #[serde(rename = "form.cancelled")]
    FormCancelled {
        id: FormId,
        #[serde(rename = "sessionID")]
        session_id: SessionId,
    },
    #[serde(rename = "session.queue.enqueued")]
    QueueEnqueued {
        #[serde(rename = "sessionID")]
        session_id: SessionId,
        #[serde(rename = "queueID")]
        queue_id: MessageId,
        item: QueueItem,
    },
    #[serde(rename = "session.queue.cancelled")]
    QueueCancelled {
        #[serde(rename = "sessionID")]
        session_id: SessionId,
        #[serde(rename = "queueID")]
        queue_id: MessageId,
    },
    #[serde(rename = "session.queue.delivery.changed")]
    QueueDeliveryChanged {
        #[serde(rename = "sessionID")]
        session_id: SessionId,
        #[serde(rename = "queueID")]
        queue_id: MessageId,
        delivery: QueueDelivery,
    },
    #[serde(rename = "session.queue.delivered")]
    QueueDelivered {
        #[serde(rename = "sessionID")]
        session_id: SessionId,
        #[serde(rename = "queueID")]
        queue_id: MessageId,
    },
    #[serde(rename = "session.turn.completed")]
    TurnCompleted {
        session_id: SessionId,
        turn_id: TurnId,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        usage: Option<TokenUsage>,
    },
    #[serde(rename = "session.turn.failed")]
    TurnFailed {
        session_id: SessionId,
        turn_id: TurnId,
        error: String,
    },
    #[serde(rename = "session.turn.cancelled")]
    TurnCancelled {
        session_id: SessionId,
        turn_id: TurnId,
    },
    #[serde(rename = "session.execution.started")]
    ExecutionStarted {
        #[serde(rename = "sessionID")]
        session_id: SessionId,
    },
    #[serde(rename = "session.execution.succeeded")]
    ExecutionSucceeded {
        #[serde(rename = "sessionID")]
        session_id: SessionId,
    },
    #[serde(rename = "session.execution.failed")]
    ExecutionFailed {
        #[serde(rename = "sessionID")]
        session_id: SessionId,
        error: SessionError,
    },
    #[serde(rename = "session.execution.interrupted")]
    ExecutionInterrupted {
        #[serde(rename = "sessionID")]
        session_id: SessionId,
        reason: ExecutionInterruptReason,
    },
    #[serde(rename = "session.step.started")]
    StepStarted {
        #[serde(rename = "sessionID")]
        session_id: SessionId,
        #[serde(rename = "assistantMessageID")]
        assistant_message_id: MessageId,
        agent: String,
        model: ModelSelection,
        /// 请求发出的 Unix 毫秒时间戳。
        started: u64,
    },
    #[serde(rename = "session.step.ended")]
    StepEnded {
        #[serde(rename = "sessionID")]
        session_id: SessionId,
        #[serde(rename = "assistantMessageID")]
        assistant_message_id: MessageId,
        finish: FinishReason,
        #[serde(rename = "rawFinish", default, skip_serializing_if = "Option::is_none")]
        raw_finish: Option<String>,
        tokens: TokenUsage,
        /// 本步骤模型流式调用的累计耗时（毫秒），不含工具执行与重试退避。
        #[serde(rename = "elapsedMs", default)]
        elapsed_ms: u64,
    },
    #[serde(rename = "session.step.failed")]
    StepFailed {
        #[serde(rename = "sessionID")]
        session_id: SessionId,
        #[serde(rename = "assistantMessageID")]
        assistant_message_id: MessageId,
        error: SessionError,
    },
    #[serde(rename = "session.text.started")]
    TextStarted {
        #[serde(rename = "sessionID")]
        session_id: SessionId,
        #[serde(rename = "assistantMessageID")]
        assistant_message_id: MessageId,
        ordinal: u32,
    },
    #[serde(rename = "session.text.delta")]
    TextDelta {
        #[serde(rename = "sessionID")]
        session_id: SessionId,
        #[serde(rename = "assistantMessageID")]
        assistant_message_id: MessageId,
        ordinal: u32,
        delta: String,
        #[serde(rename = "stepTitle", default, skip_serializing_if = "Option::is_none")]
        step_title: Option<String>,
    },
    #[serde(rename = "session.text.ended")]
    TextEnded {
        #[serde(rename = "sessionID")]
        session_id: SessionId,
        #[serde(rename = "assistantMessageID")]
        assistant_message_id: MessageId,
        ordinal: u32,
        text: String,
        #[serde(rename = "stepTitle", default, skip_serializing_if = "Option::is_none")]
        step_title: Option<String>,
    },
    #[serde(rename = "session.reasoning.started")]
    ReasoningStarted {
        #[serde(rename = "sessionID")]
        session_id: SessionId,
        #[serde(rename = "assistantMessageID")]
        assistant_message_id: MessageId,
        ordinal: u32,
    },
    #[serde(rename = "session.reasoning.delta")]
    ReasoningDelta {
        #[serde(rename = "sessionID")]
        session_id: SessionId,
        #[serde(rename = "assistantMessageID")]
        assistant_message_id: MessageId,
        ordinal: u32,
        delta: String,
    },
    #[serde(rename = "session.reasoning.ended")]
    ReasoningEnded {
        #[serde(rename = "sessionID")]
        session_id: SessionId,
        #[serde(rename = "assistantMessageID")]
        assistant_message_id: MessageId,
        ordinal: u32,
        text: String,
    },
    #[serde(rename = "session.tool.input.started")]
    ToolInputStarted {
        #[serde(rename = "sessionID")]
        session_id: SessionId,
        #[serde(rename = "assistantMessageID")]
        assistant_message_id: MessageId,
        id: String,
        name: String,
    },
    #[serde(rename = "session.tool.input.delta")]
    ToolInputDelta {
        #[serde(rename = "sessionID")]
        session_id: SessionId,
        #[serde(rename = "assistantMessageID")]
        assistant_message_id: MessageId,
        id: String,
        delta: String,
    },
    #[serde(rename = "session.tool.input.ended")]
    ToolInputEnded {
        #[serde(rename = "sessionID")]
        session_id: SessionId,
        #[serde(rename = "assistantMessageID")]
        assistant_message_id: MessageId,
        id: String,
        text: String,
    },
    #[serde(rename = "session.tool.called")]
    ToolCalled {
        #[serde(rename = "sessionID")]
        session_id: SessionId,
        #[serde(rename = "assistantMessageID")]
        assistant_message_id: MessageId,
        id: String,
        input: Value,
        executed: bool,
    },
    #[serde(rename = "session.tool.success")]
    ToolSuccess {
        #[serde(rename = "sessionID")]
        session_id: SessionId,
        #[serde(rename = "assistantMessageID")]
        assistant_message_id: MessageId,
        id: String,
        /// 工具成功输出的模型表示；过渡简化：TS 为内容片段数组。
        content: String,
        executed: bool,
    },
    #[serde(rename = "session.tool.failed")]
    ToolFailed {
        #[serde(rename = "sessionID")]
        session_id: SessionId,
        #[serde(rename = "assistantMessageID")]
        assistant_message_id: MessageId,
        id: String,
        error: SessionError,
        executed: bool,
    },
    #[serde(rename = "session.retry.scheduled")]
    RetryScheduled {
        #[serde(rename = "sessionID")]
        session_id: SessionId,
        #[serde(rename = "assistantMessageID")]
        assistant_message_id: MessageId,
        attempt: u32,
        /// 下次重试的 Unix 毫秒时间戳。
        at: u64,
        error: SessionError,
    },
    #[serde(rename = "config.updated")]
    ConfigUpdated {},
    #[serde(rename = "provider.updated")]
    ProviderUpdated {},
    #[serde(rename = "model.updated")]
    ModelUpdated {},
    #[serde(rename = "credential.updated")]
    CredentialUpdated {},
    #[serde(rename = "credential.switched")]
    CredentialSwitched {
        #[serde(rename = "integrationID")]
        integration_id: String,
        #[serde(rename = "credentialID")]
        credential_id: Option<CredentialId>,
    },
    #[serde(rename = "plugin.updated")]
    PluginUpdated {},
    #[serde(rename = "integration.updated")]
    IntegrationUpdated {},
}

impl Event {
    /// SSE 的 event 名，与序列化后的 `type` 字段一致。
    pub fn name(&self) -> &'static str {
        match self {
            Self::SessionCreated { .. } => "session.created",
            Self::MessageAppended { .. } => "session.message.appended",
            Self::TurnStarted { .. } => "session.turn.started",
            Self::AssistantDelta { .. } => "session.assistant.delta",
            Self::ToolStarted { .. } => "session.tool.started",
            Self::ToolCompleted { .. } => "session.tool.completed",
            Self::PermissionRequested { .. } => "permission.requested",
            Self::PermissionResolved { .. } => "permission.resolved",
            Self::FormCreated { .. } => "form.created",
            Self::FormReplied { .. } => "form.replied",
            Self::FormCancelled { .. } => "form.cancelled",
            Self::QueueEnqueued { .. } => "session.queue.enqueued",
            Self::QueueCancelled { .. } => "session.queue.cancelled",
            Self::QueueDeliveryChanged { .. } => "session.queue.delivery.changed",
            Self::QueueDelivered { .. } => "session.queue.delivered",
            Self::TurnCompleted { .. } => "session.turn.completed",
            Self::TurnFailed { .. } => "session.turn.failed",
            Self::TurnCancelled { .. } => "session.turn.cancelled",
            Self::ExecutionStarted { .. } => "session.execution.started",
            Self::ExecutionSucceeded { .. } => "session.execution.succeeded",
            Self::ExecutionFailed { .. } => "session.execution.failed",
            Self::ExecutionInterrupted { .. } => "session.execution.interrupted",
            Self::StepStarted { .. } => "session.step.started",
            Self::StepEnded { .. } => "session.step.ended",
            Self::StepFailed { .. } => "session.step.failed",
            Self::TextStarted { .. } => "session.text.started",
            Self::TextDelta { .. } => "session.text.delta",
            Self::TextEnded { .. } => "session.text.ended",
            Self::ReasoningStarted { .. } => "session.reasoning.started",
            Self::ReasoningDelta { .. } => "session.reasoning.delta",
            Self::ReasoningEnded { .. } => "session.reasoning.ended",
            Self::ToolInputStarted { .. } => "session.tool.input.started",
            Self::ToolInputDelta { .. } => "session.tool.input.delta",
            Self::ToolInputEnded { .. } => "session.tool.input.ended",
            Self::ToolCalled { .. } => "session.tool.called",
            Self::ToolSuccess { .. } => "session.tool.success",
            Self::ToolFailed { .. } => "session.tool.failed",
            Self::RetryScheduled { .. } => "session.retry.scheduled",
            Self::ConfigUpdated {} => "config.updated",
            Self::ProviderUpdated {} => "provider.updated",
            Self::ModelUpdated {} => "model.updated",
            Self::CredentialUpdated {} => "credential.updated",
            Self::CredentialSwitched { .. } => "credential.switched",
            Self::PluginUpdated {} => "plugin.updated",
            Self::IntegrationUpdated {} => "integration.updated",
        }
    }
}
