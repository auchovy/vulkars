// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 时间线滚动跟随状态机与回答页投影（对应 `packages/app/src/session/timeline/**`）。
//!
//! 上半部分是滚动跟随状态机的纯逻辑移植（`timeline/machine.ts`）；下半部分把
//! [`SessionModel`] 映射为 [`SessionMessageInfo`] 窗口并交给 `timeline::answer`
//! 生成回答页快照。渲染组件位于 [`crate::session::view::timeline`]。

use std::collections::HashMap;
use std::rc::Rc;

use serde_json::{Map, Value};
use timeline::shared::Shared;
use timeline::message::{
    AssistantContent, AssistantMessage, AssistantRetry, ErrorResponse as TimelineErrorResponse,
    IdleMessage, IdleOutcome, MessageBase, MessageTime, ModelRef, SessionError as TimelineError,
    SessionMessageInfo, ToolPart as TimelineToolPart, ToolState, ToolTime, UserMessage,
};
use timeline::types::Snapshot;

use protocol::error::SessionError as ProtocolError;

use super::model::{
    ExecutionState, MessagePart, SessionModel, TimelineMessage, ToolPart, ToolStatus,
};

/// 距离底部不超过该值就算“在末尾”。
pub const END_EPSILON: f32 = 0.5;
/// 页面缩放时滚动位置可能离底部最多 4px。
pub const ZOOM_SLACK: f32 = 4.0;
/// 滚动范围不超过该值表示内容没有溢出。
pub const MIN_OVERFLOW: f32 = 1.0;

/// 揭示出来的工具调用或恢复到的行，其顶部在用户主动滚动前保持不动。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FollowAnchor {
    pub key: String,
    pub part_id: Option<String>,
}

impl FollowAnchor {
    pub fn new(key: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            part_id: None,
        }
    }

    pub fn with_part(key: impl Into<String>, part_id: Option<String>) -> Self {
        Self {
            key: key.into(),
            part_id,
        }
    }
}

/// 用户与时间线的接触方式。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FollowGesture {
    Pointer,
    Touch,
    NestedTouch,
    Momentum,
}

#[derive(Clone, Debug, PartialEq)]
pub enum FollowState {
    /// 把最新内容保持在视图底部。
    Following { gesture: Option<FollowGesture> },
    /// 仍在跟随，下一帧会排队滚动到底部。
    Returning {
        attempt: u32,
        gesture: Option<FollowGesture>,
    },
    /// 保持用户当前的位置。
    Detached {
        gesture: Option<FollowGesture>,
        end_pending: bool,
    },
    /// 把展开的工具调用固定在原位。
    Anchored { anchor: FollowAnchor },
    /// 本次激活仍欠一次落到底部的滚动。
    Landing { deadline: u64 },
}

#[derive(Clone, Debug, PartialEq)]
pub enum FollowEvent {
    Follow,
    ReturnStart {
        attempt: u32,
    },
    ReturnRun {
        attempt: u32,
    },
    Detach,
    Anchor(FollowAnchor),
    Release,
    ScrollIntent {
        upward: bool,
        overflow: bool,
    },
    PointerDown,
    PointerUp,
    TouchStart {
        nested: bool,
    },
    TouchDrag {
        overflow: bool,
    },
    TouchEnd {
        scrolling: bool,
    },
    Scroll {
        scroll_top: f32,
        previous_top: f32,
        max_scroll: f32,
        previous_max_scroll: f32,
    },
    ScrollSettled {
        at_reachable_end: bool,
    },
    LandingStart {
        deadline: u64,
    },
    LandingCancel,
    Landed,
    LandingExpire {
        now: u64,
    },
}

pub fn create_follow_state() -> FollowState {
    FollowState::Following { gesture: None }
}

/// 纯状态迁移；不适用的事件返回等价状态。
pub fn transition_follow(state: &FollowState, event: &FollowEvent) -> FollowState {
    match event {
        FollowEvent::Anchor(anchor) => FollowState::Anchored {
            anchor: anchor.clone(),
        },
        FollowEvent::LandingStart { deadline } => FollowState::Landing {
            deadline: *deadline,
        },
        FollowEvent::LandingCancel => match state {
            FollowState::Landing { .. } => detached_state(None, false),
            _ => state.clone(),
        },
        FollowEvent::Landed => match state {
            FollowState::Landing { .. } => following_state(None),
            _ => state.clone(),
        },
        FollowEvent::LandingExpire { now } => match state {
            FollowState::Landing { deadline } if *now >= *deadline => detached_state(None, false),
            _ => state.clone(),
        },
        FollowEvent::ReturnStart { attempt } => FollowState::Returning {
            attempt: *attempt,
            gesture: match state {
                FollowState::Anchored { .. } | FollowState::Landing { .. } => None,
                _ => contact(state_gesture(state)),
            },
        },
        FollowEvent::ReturnRun { attempt } => match state {
            FollowState::Returning {
                attempt: current,
                gesture,
            } if current == attempt => following_state(gesture.clone()),
            _ => state.clone(),
        },
        FollowEvent::Follow => match state {
            FollowState::Anchored { .. } => following_state(None),
            FollowState::Detached { gesture, .. } => following_state(contact(gesture.clone())),
            FollowState::Following { .. } => with_gesture(state, contact(state_gesture(state))),
            _ => state.clone(),
        },
        _ => match state {
            FollowState::Anchored { .. } => release_anchor(state, event),
            _ => transition_unanchored(state, event),
        },
    }
}

fn transition_unanchored(state: &FollowState, event: &FollowEvent) -> FollowState {
    match event {
        FollowEvent::Detach => {
            if matches!(state, FollowState::Detached { .. }) {
                state.clone()
            } else {
                let gesture = match state {
                    FollowState::Landing { .. } => None,
                    _ => state_gesture(state),
                };
                detached_state(gesture, false)
            }
        }
        FollowEvent::Release => match state {
            FollowState::Landing { .. } => detached_state(None, false),
            _ => with_gesture(state, contact(state_gesture(state))),
        },
        FollowEvent::ScrollIntent { upward, overflow } => {
            if *upward && *overflow && !matches!(state, FollowState::Detached { .. }) {
                let gesture = match state {
                    FollowState::Landing { .. } => None,
                    _ => state_gesture(state),
                };
                detached_state(gesture, false)
            } else {
                state.clone()
            }
        }
        FollowEvent::PointerDown => {
            if matches!(state, FollowState::Landing { .. }) {
                detached_state(Some(FollowGesture::Pointer), false)
            } else if touch_held(state_gesture(state).as_ref()) {
                state.clone()
            } else {
                with_gesture(state, Some(FollowGesture::Pointer))
            }
        }
        FollowEvent::PointerUp => {
            if !matches!(state, FollowState::Landing { .. })
                && state_gesture(state) == Some(FollowGesture::Pointer)
            {
                with_gesture(state, None)
            } else {
                state.clone()
            }
        }
        FollowEvent::TouchStart { nested } => {
            let gesture = if *nested {
                FollowGesture::NestedTouch
            } else {
                FollowGesture::Touch
            };
            with_gesture(state, Some(gesture))
        }
        FollowEvent::TouchDrag { overflow } => {
            if !matches!(
                state,
                FollowState::Detached { .. } | FollowState::Landing { .. }
            ) && state_gesture(state) == Some(FollowGesture::Touch)
                && *overflow
            {
                detached_state(Some(FollowGesture::Touch), false)
            } else {
                state.clone()
            }
        }
        FollowEvent::TouchEnd { scrolling } => {
            if !matches!(state, FollowState::Landing { .. })
                && touch_held(state_gesture(state).as_ref())
            {
                let gesture = if *scrolling {
                    Some(FollowGesture::Momentum)
                } else {
                    None
                };
                with_gesture(state, gesture)
            } else {
                state.clone()
            }
        }
        FollowEvent::Scroll {
            scroll_top,
            previous_top,
            max_scroll,
            previous_max_scroll,
        } => scrolled(
            state,
            *scroll_top,
            *previous_top,
            *max_scroll,
            *previous_max_scroll,
        ),
        FollowEvent::ScrollSettled { at_reachable_end } => settled(state, *at_reachable_end),
        _ => state.clone(),
    }
}

pub fn is_following(state: &FollowState) -> bool {
    matches!(
        state,
        FollowState::Following { .. } | FollowState::Returning { .. } | FollowState::Landing { .. }
    )
}

pub fn follow_anchor(state: &FollowState) -> Option<&FollowAnchor> {
    match state {
        FollowState::Anchored { anchor } => Some(anchor),
        _ => None,
    }
}

/// iOS 在惯性滚动结束前会延迟应用滚动位置，因此需要延迟尺寸补偿。
pub fn defers_adjustments(state: &FollowState) -> bool {
    match state {
        FollowState::Detached {
            gesture: Some(gesture),
            ..
        } => *gesture != FollowGesture::Pointer,
        _ => false,
    }
}

/// 探测缩放后的底部会写 `scrollTop`，因此要等滚动停下且手指抬起。
pub fn needs_end_probe(state: &FollowState) -> bool {
    match state {
        FollowState::Detached {
            gesture,
            end_pending: true,
        } => !touch_held(gesture.as_ref()),
        _ => false,
    }
}

fn release_anchor(state: &FollowState, event: &FollowEvent) -> FollowState {
    match event {
        FollowEvent::Release | FollowEvent::ScrollIntent { .. } => detached_state(None, false),
        FollowEvent::PointerDown => detached_state(Some(FollowGesture::Pointer), false),
        FollowEvent::TouchStart { nested } => detached_state(
            Some(if *nested {
                FollowGesture::NestedTouch
            } else {
                FollowGesture::Touch
            }),
            false,
        ),
        _ => state.clone(),
    }
}

fn scrolled(
    state: &FollowState,
    scroll_top: f32,
    previous_top: f32,
    max_scroll: f32,
    previous_max_scroll: f32,
) -> FollowState {
    if matches!(state, FollowState::Landing { .. }) {
        return state.clone();
    }
    let arrived = scroll_top > previous_top + END_EPSILON || max_scroll < previous_max_scroll;
    let moved_up = scroll_top < previous_top - END_EPSILON;
    let at_end = (max_scroll <= MIN_OVERFLOW && previous_max_scroll > MIN_OVERFLOW)
        || (arrived && max_scroll - scroll_top <= END_EPSILON);
    let gesture = state_gesture(state);

    let FollowState::Detached {
        gesture: current_gesture,
        end_pending: previous_end_pending,
    } = state
    else {
        return if !at_end && moved_up && gesture.is_some() {
            detached_state(gesture, false)
        } else {
            state.clone()
        };
    };

    if at_end {
        return following_state(current_gesture.clone());
    }
    let end_pending = if arrived
        && max_scroll - scroll_top <= ZOOM_SLACK
        && !(moved_up && current_gesture.is_some())
    {
        true
    } else if scroll_top < previous_top {
        false
    } else {
        *previous_end_pending
    };
    if end_pending == *previous_end_pending {
        state.clone()
    } else {
        detached_state(current_gesture.clone(), end_pending)
    }
}

fn settled(state: &FollowState, at_reachable_end: bool) -> FollowState {
    if matches!(state, FollowState::Landing { .. }) {
        return state.clone();
    }
    let gesture = state_gesture(state);
    if touch_held(gesture.as_ref()) {
        return state.clone();
    }
    let gesture = contact(gesture);
    match state {
        FollowState::Detached {
            end_pending: true, ..
        } => {
            if at_reachable_end {
                following_state(gesture)
            } else {
                detached_state(gesture, false)
            }
        }
        _ => with_gesture(state, gesture),
    }
}

fn following_state(gesture: Option<FollowGesture>) -> FollowState {
    FollowState::Following { gesture }
}

fn detached_state(gesture: Option<FollowGesture>, end_pending: bool) -> FollowState {
    FollowState::Detached {
        gesture,
        end_pending,
    }
}

fn state_gesture(state: &FollowState) -> Option<FollowGesture> {
    match state {
        FollowState::Following { gesture }
        | FollowState::Returning { gesture, .. }
        | FollowState::Detached { gesture, .. } => gesture.clone(),
        FollowState::Anchored { .. } | FollowState::Landing { .. } => None,
    }
}

fn with_gesture(state: &FollowState, gesture: Option<FollowGesture>) -> FollowState {
    if matches!(state, FollowState::Landing { .. }) {
        return detached_state(gesture, false);
    }
    if state_gesture(state) == gesture {
        return state.clone();
    }
    match state {
        FollowState::Following { .. } => following_state(gesture),
        FollowState::Detached { end_pending, .. } => detached_state(gesture, *end_pending),
        FollowState::Returning { attempt, .. } => FollowState::Returning {
            attempt: *attempt,
            gesture,
        },
        FollowState::Anchored { .. } => state.clone(),
        FollowState::Landing { .. } => detached_state(gesture, false),
    }
}

/// 只有仍在接触期间才保留手势，惯性滚动结束。
fn contact(gesture: Option<FollowGesture>) -> Option<FollowGesture> {
    gesture.filter(|item| *item != FollowGesture::Momentum)
}

fn touch_held(gesture: Option<&FollowGesture>) -> bool {
    matches!(
        gesture,
        Some(FollowGesture::Touch) | Some(FollowGesture::NestedTouch)
    )
}

/// 投影结果：消息窗口与回答页快照一起交给视图层。
///
/// `messages` 供回答页页脚读取投影快照之外的事实（模型、代理、token 与完成时间）；
/// `snapshot` 是 `timeline::answer` 生成的节点、分组与轮次。
pub struct ProjectedTimeline {
    pub messages: Vec<Rc<SessionMessageInfo>>,
    pub snapshot: Snapshot,
}

/// 按消息修订号缓存的投影结果；流式 token 只重映射发生变化的那条消息。
/// 工具片段按自身修订号另行缓存，未变化的工具输出不会重复克隆。
#[derive(Default)]
pub struct MessageCache {
    entries: HashMap<String, (u64, Rc<SessionMessageInfo>)>,
    tools: HashMap<String, HashMap<String, (u64, i64, Shared<TimelineToolPart>)>>,
}

impl MessageCache {
    pub fn clear(&mut self) {
        self.entries.clear();
        self.tools.clear();
    }
}

/// 把会话模型投影成回答页快照；上一版快照用于复用未变化的节点与条目。
pub fn project_answer(
    model: &SessionModel,
    previous: Option<&Snapshot>,
    cache: &mut MessageCache,
) -> ProjectedTimeline {
    let messages = map_model_messages(model, cache);
    let refs: Vec<&SessionMessageInfo> = messages.iter().map(Rc::as_ref).collect();
    let snapshot = timeline::answer::project_timeline(&refs, previous, None);
    ProjectedTimeline { messages, snapshot }
}

fn map_model_messages(
    model: &SessionModel,
    cache: &mut MessageCache,
) -> Vec<Rc<SessionMessageInfo>> {
    let visible: Vec<&TimelineMessage> = model.visible_messages().collect();
    let mut messages = Vec::with_capacity(visible.len() + 1);
    for message in &visible {
        let cached = cache
            .entries
            .get(message.id.as_str())
            .filter(|(version, _)| *version == message.version)
            .map(|(_, info)| info.clone());
        let info = match cached {
            Some(info) => info,
            None => {
                let info = Rc::new(map_message(model, message, cache));
                cache.entries.insert(
                    message.id.as_str().to_owned(),
                    (message.version, info.clone()),
                );
                info
            }
        };
        messages.push(info);
    }
    if let Some(idle) = terminal_idle(model, &visible) {
        messages.push(Rc::new(SessionMessageInfo::Idle(idle)));
    }
    messages
}

fn map_message(
    model: &SessionModel,
    message: &TimelineMessage,
    cache: &mut MessageCache,
) -> SessionMessageInfo {
    if message.is_user() {
        return SessionMessageInfo::User(map_user(message));
    }
    SessionMessageInfo::Assistant(map_assistant(model, message, cache))
}

fn map_user(message: &TimelineMessage) -> UserMessage {
    let files: Vec<Value> = message
        .parts
        .iter()
        .filter_map(|part| match part {
            MessagePart::File(file) => Some(serde_json::json!({
                "type": "file",
                "uri": file.uri,
                "mime": file.mime,
                "name": file.name,
            })),
            _ => None,
        })
        .collect();
    UserMessage {
        base: message_base(
            message.id.as_str(),
            message.created_at,
            Some(message.created_at),
        ),
        text: message.text(),
        files: (!files.is_empty()).then_some(files),
        agents: None,
        skills: None,
    }
}

fn map_assistant(
    model: &SessionModel,
    message: &TimelineMessage,
    cache: &mut MessageCache,
) -> AssistantMessage {
    let created = if message.created_at > 0 {
        message.created_at
    } else {
        message
            .step
            .as_ref()
            .map(|step| step.started as i64)
            .unwrap_or(0)
    };
    let mut content = Vec::with_capacity(message.parts.len());
    let mut step_title = message
        .step_title
        .as_deref()
        .map(str::trim)
        .filter(|title| !title.is_empty())
        .map(str::to_owned);
    for part in &message.parts {
        match part {
            MessagePart::Text(text) => {
                if step_title.is_none() {
                    step_title = text
                        .step_title
                        .as_deref()
                        .map(str::trim)
                        .filter(|title| !title.is_empty())
                        .map(str::to_owned);
                }
                content.push(AssistantContent::Text {
                    text: text.text.clone(),
                    native: None,
                });
            }
            MessagePart::Reasoning(reasoning) => {
                content.push(AssistantContent::Reasoning {
                    text: reasoning.text.clone(),
                    native: None,
                    time: None,
                });
            }
            MessagePart::Tool(tool) => {
                let cached = cache
                    .tools
                    .get(message.id.as_str())
                    .and_then(|tools| tools.get(tool.id.as_str()))
                    .filter(|(version, tool_created, _)| {
                        *version == tool.version && *tool_created == created
                    })
                    .map(|(_, _, part)| part.clone());
                let part = match cached {
                    Some(part) => part,
                    None => {
                        let part = Shared::new(map_tool(tool, created));
                        cache
                            .tools
                            .entry(message.id.as_str().to_owned())
                            .or_default()
                            .insert(
                                tool.id.clone(),
                                (tool.version, created, part.clone()),
                            );
                        part
                    }
                };
                content.push(AssistantContent::Tool(part));
            }
            MessagePart::File(_) => {}
        }
    }
    let metadata = step_title.map(|title| {
        let mut map = Map::new();
        map.insert("stepTitle".to_owned(), Value::String(title));
        map
    });
    let retry = model
        .retry
        .as_ref()
        .filter(|retry| retry.message_id.as_str() == message.id.as_str())
        .map(|retry| AssistantRetry {
            attempt: retry.attempt,
            at: retry.at as i64,
            error: map_error(&retry.error),
        });
    let (agent, model_ref, raw_finish, tokens, error) = match &message.step {
        Some(step) => (
            step.agent.clone(),
            ModelRef {
                id: step.model.model.clone(),
                provider_id: step.model.provider_id.as_str().to_owned(),
                variant: step.model.variant.clone(),
            },
            step.raw_finish.clone(),
            step.tokens.map(|tokens| {
                serde_json::json!({
                    "input": tokens.input_tokens,
                    "output": tokens.output_tokens,
                    "reasoning": 0,
                    "cache": { "read": 0, "write": 0 },
                })
            }),
            step.error.as_ref().map(map_error),
        ),
        None => (
            String::new(),
            ModelRef {
                id: String::new(),
                provider_id: String::new(),
                variant: None,
            },
            None,
            None,
            None,
        ),
    };
    let completed = if message.streaming {
        None
    } else {
        Some(created)
    };
    AssistantMessage {
        base: MessageBase {
            metadata,
            ..message_base(message.id.as_str(), created, completed)
        },
        agent,
        model: model_ref,
        content,
        snapshot: None,
        finish: None,
        raw_finish,
        native: None,
        cost: None,
        tokens,
        error,
        retry,
    }
}

fn map_tool(tool: &ToolPart, created: i64) -> TimelineToolPart {
    let (state, completed) = match &tool.status {
        ToolStatus::Inputting(raw) => (ToolState::Streaming { input: raw.clone() }, None),
        ToolStatus::Running(input) => (
            ToolState::Running {
                input: value_map(input),
                metadata: Map::new(),
            },
            None,
        ),
        ToolStatus::Succeeded { input, output } => (
            ToolState::Completed {
                input: value_map(input),
                content: vec![serde_json::json!({ "type": "text", "text": output })],
                metadata: None,
            },
            Some(created),
        ),
        ToolStatus::Failed { input, error } => (
            ToolState::Error {
                input: value_map(input),
                error: map_error(error),
                content: None,
                metadata: None,
            },
            Some(created),
        ),
    };
    TimelineToolPart {
        id: tool.id.clone(),
        name: tool.name.clone(),
        icon: None,
        executed: Some(tool.executed),
        native: None,
        state,
        time: ToolTime {
            created,
            ran: None,
            completed,
        },
        version: tool.version,
    }
}

fn value_map(value: &Value) -> Map<String, Value> {
    match value {
        Value::Object(map) => map.clone(),
        Value::Null => Map::new(),
        other => {
            let mut map = Map::new();
            map.insert("value".to_owned(), other.clone());
            map
        }
    }
}

fn map_error(error: &ProtocolError) -> TimelineError {
    TimelineError {
        kind: error.kind.clone(),
        message: error.message.clone(),
        status: error.status.map(i64::from),
        response: error
            .response
            .as_ref()
            .map(|response| TimelineErrorResponse {
                body: response.body.clone(),
            }),
        retry_after_ms: error.retry_after_ms.map(|value| value as i64),
    }
}

fn message_base(id: &str, created: i64, completed: Option<i64>) -> MessageBase {
    MessageBase {
        id: id.to_owned(),
        metadata: None,
        time: MessageTime {
            created,
            streamed: None,
            completed,
        },
    }
}

/// 模型不在运行中时补一条 idle 消息，闭合最后一个轮次并承载失败/中断状态。
fn terminal_idle(model: &SessionModel, messages: &[&TimelineMessage]) -> Option<IdleMessage> {
    let last = messages.last()?;
    if model.execution.is_running() || model.is_busy() {
        return None;
    }
    let (outcome, error) = match &model.execution {
        ExecutionState::Failed(error) => (IdleOutcome::Failed, Some(map_error(error))),
        ExecutionState::Interrupted(_) => (IdleOutcome::Interrupted, None),
        ExecutionState::Idle | ExecutionState::Succeeded => (IdleOutcome::Succeeded, None),
        ExecutionState::Running => return None,
    };
    let created = last.created_at;
    Some(IdleMessage {
        base: message_base(
            &format!("idle:{}", last.id.as_str()),
            created,
            Some(created),
        ),
        outcome,
        error,
    })
}
