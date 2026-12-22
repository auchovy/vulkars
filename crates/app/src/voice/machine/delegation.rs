// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

// ---------------------------------------------------------------------------
// 委派状态机（machine.ts）
// ---------------------------------------------------------------------------

use super::{ToolCall, VoiceEvent};

pub const MAX_ROUNDS: u32 = 50;

/// 委派者从委派开始，或从工具输出恢复它开始，完成一次响应的时限。
pub const RESPONSE_TIMEOUT: u64 = 60_000;

/// 一轮里每个工具调用的时限；高于 `wait_for_session` 服务端 90 秒等待。
pub const TOOL_TIMEOUT: u64 = 100_000;

/// 一轮中超时仍未完成调用的输出。
pub const TIMED_OUT: &str = "{\"error\":\"Tool request timed out. Do not claim it succeeded or resend an uncertain admission.\"}";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolOutput {
    pub call_id: String,
    pub output: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DelegationPhase {
    /// 等待委派者响应结束，同时收集它发出的函数调用。
    Responding {
        attempt: u64,
        response_id: Option<String>,
        calls: Vec<ToolCall>,
    },
    /// 按顺序在本地运行上一轮响应的函数调用；Live 等待每个调用的输出。
    Running {
        attempt: u64,
        outputs: Vec<ToolOutput>,
        pending: Vec<String>,
    },
}

impl DelegationPhase {
    pub fn attempt(&self) -> u64 {
        match self {
            Self::Responding { attempt, .. } | Self::Running { attempt, .. } => *attempt,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Delegation {
    pub id: String,
    /// 工具默认操作的会话；`open_session` 会移动它。
    pub session_id: String,
    pub transcript: Vec<String>,
    pub rounds: u32,
    /// 该委派收到过的所有函数调用，避免重播的条目再次执行。
    pub call_ids: Vec<String>,
    pub phase: DelegationPhase,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct VoiceDelegationState {
    /// 上一个尝试编号。每个阶段取新编号，迟到的计时器或轮次会被忽略。
    pub seq: u64,
    /// 打开的委派，最旧在前。
    pub delegations: Vec<Delegation>,
    /// 已完成的响应；Live 可能重复终态事件。
    pub finished: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResponseOutcome {
    Completed,
    Failed,
    Incomplete,
    Cancelled,
}

impl ResponseOutcome {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Incomplete => "incomplete",
            Self::Cancelled => "cancelled",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VoiceDelegationEvent {
    DelegationCreated {
        id: String,
        session_id: String,
        transcript: Vec<String>,
    },
    /// 响应事件给出所属委派，或在 Live 不知道时留空。
    ResponseCreated {
        delegation_id: Option<String>,
        response_id: Option<String>,
    },
    ResponseCall {
        delegation_id: Option<String>,
        response_id: Option<String>,
        call: ToolCall,
    },
    ResponseFinished {
        delegation_id: Option<String>,
        response_id: Option<String>,
        outcome: ResponseOutcome,
    },
    /// 一轮中的一个调用完成；`session_id` 是之后工具的默认会话。
    ToolCompleted {
        id: String,
        attempt: u64,
        session_id: String,
        output: ToolOutput,
    },
    /// `channel_open` 表示计时器触发时 Live 数据通道还能否接收工具输出。
    DelegationTimeout {
        id: String,
        attempt: u64,
        channel_open: bool,
    },
    CallReset,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FinishOutcome {
    Answered,
    Discarded,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DelegationRequest {
    pub id: String,
    pub session_id: String,
    pub transcript: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VoiceDelegationEffect {
    /// 替换委派的计时器；触发时以该尝试编号派发 `delegation.timeout`。
    Deadline { id: String, attempt: u64, ms: u64 },
    /// 按顺序运行调用，并在每个调用完成时以该尝试编号派发 `tool.completed`。
    Round {
        id: String,
        attempt: u64,
        request: DelegationRequest,
        calls: Vec<ToolCall>,
    },
    /// 中止委派正在运行的工具；状态机已经忽略迟到的结果。
    Abort { id: String },
    /// 把输出发给 Live，并请求委派者继续。
    Outputs { outputs: Vec<ToolOutput> },
    /// 清除委派的计时器与工具。已回答的记录用尽；被丢弃的记录会再次提供。
    Finish { id: String, outcome: FinishOutcome },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VoiceDelegationTransition {
    pub state: VoiceDelegationState,
    pub effects: Vec<VoiceDelegationEffect>,
}

pub fn create_voice_delegation_state() -> VoiceDelegationState {
    VoiceDelegationState::default()
}

pub fn has_delegation(state: &VoiceDelegationState, id: &str) -> bool {
    state
        .delegations
        .iter()
        .any(|delegation| delegation.id == id)
}

/// 只要还有委派打开，会话回复就等待，避免盖过它的回答。
pub fn delegating(state: &VoiceDelegationState) -> bool {
    !state.delegations.is_empty()
}

pub fn transition_voice_delegation(
    state: VoiceDelegationState,
    event: VoiceDelegationEvent,
) -> VoiceDelegationTransition {
    match event {
        VoiceDelegationEvent::DelegationCreated {
            id,
            session_id,
            transcript,
        } => {
            if has_delegation(&state, &id) {
                return unchanged_delegation(state);
            }
            let attempt = state.seq + 1;
            let mut next = state;
            next.seq = attempt;
            next.delegations.push(Delegation {
                id: id.clone(),
                session_id,
                transcript,
                rounds: 0,
                call_ids: Vec::new(),
                phase: DelegationPhase::Responding {
                    attempt,
                    response_id: None,
                    calls: Vec::new(),
                },
            });
            VoiceDelegationTransition {
                state: next,
                effects: vec![VoiceDelegationEffect::Deadline {
                    id,
                    attempt,
                    ms: RESPONSE_TIMEOUT,
                }],
            }
        }
        VoiceDelegationEvent::CallReset => {
            let mut next = state;
            let delegations = std::mem::take(&mut next.delegations);
            next.finished
                .extend(delegations.iter().filter_map(abandoned));
            let effects = delegations
                .iter()
                .map(|delegation| VoiceDelegationEffect::Finish {
                    id: delegation.id.clone(),
                    outcome: FinishOutcome::Discarded,
                })
                .collect();
            VoiceDelegationTransition {
                state: next,
                effects,
            }
        }
        VoiceDelegationEvent::DelegationTimeout {
            id,
            attempt,
            channel_open,
        } => {
            let Some(index) = state
                .delegations
                .iter()
                .position(|delegation| delegation.id == id)
            else {
                return unchanged_delegation(state);
            };
            let delegation = state.delegations[index].clone();
            if delegation.phase.attempt() != attempt {
                return unchanged_delegation(state);
            }
            if let DelegationPhase::Running {
                outputs, pending, ..
            } = &delegation.phase
            {
                if channel_open {
                    // Live 等待每个调用的输出；错误让委派者告诉用户，而不是永远等待。
                    // 已完成的调用保留真实输出，避免把已交付的消息报成不确定。
                    let mut combined = outputs.clone();
                    combined.extend(pending.iter().map(|call_id| ToolOutput {
                        call_id: call_id.clone(),
                        output: TIMED_OUT.to_string(),
                    }));
                    let mut resumed = resume_delegation(state, delegation.clone(), combined);
                    let mut effects = vec![VoiceDelegationEffect::Abort {
                        id: delegation.id.clone(),
                    }];
                    effects.extend(resumed.effects);
                    resumed.effects = effects;
                    return resumed;
                }
            }
            let mut next = state;
            if let Some(response_id) = abandoned(&delegation) {
                next.finished.push(response_id);
            }
            finish_delegation(next, &delegation, FinishOutcome::Discarded)
        }
        VoiceDelegationEvent::ToolCompleted {
            id,
            attempt,
            session_id,
            output,
        } => {
            let Some(index) = state
                .delegations
                .iter()
                .position(|delegation| delegation.id == id)
            else {
                return unchanged_delegation(state);
            };
            let found = state.delegations[index].clone();
            let DelegationPhase::Running {
                attempt: phase_attempt,
                pending,
                ..
            } = &found.phase
            else {
                return unchanged_delegation(state);
            };
            if *phase_attempt != attempt || !pending.contains(&output.call_id) {
                return unchanged_delegation(state);
            }
            let mut delegation = found;
            delegation.session_id = session_id;
            if let DelegationPhase::Running {
                outputs,
                pending,
                attempt: _,
            } = &mut delegation.phase
            {
                outputs.push(output.clone());
                pending.retain(|call_id| call_id != &output.call_id);
            }
            let remaining = match &delegation.phase {
                DelegationPhase::Running { outputs, .. } => outputs.clone(),
                DelegationPhase::Responding { .. } => unreachable!("上面已确认处于运行状态"),
            };
            let is_pending = matches!(&delegation.phase, DelegationPhase::Running { pending, .. } if !pending.is_empty());
            if is_pending {
                VoiceDelegationTransition {
                    state: replace_delegation(state, delegation),
                    effects: Vec::new(),
                }
            } else {
                resume_delegation(state, delegation, remaining)
            }
        }
        VoiceDelegationEvent::ResponseCreated {
            delegation_id,
            response_id,
        } => responded_delegation(
            state,
            ResponseEvent::Created {
                delegation_id,
                response_id,
            },
        ),
        VoiceDelegationEvent::ResponseCall {
            delegation_id,
            response_id,
            call,
        } => responded_delegation(
            state,
            ResponseEvent::Call {
                delegation_id,
                response_id,
                call,
            },
        ),
        VoiceDelegationEvent::ResponseFinished {
            delegation_id,
            response_id,
            outcome,
        } => responded_delegation(
            state,
            ResponseEvent::Finished {
                delegation_id,
                response_id,
                outcome,
            },
        ),
    }
}

/// 把 Live 事件映射为委派状态机事件，并从解码结果里取响应 ID。
pub fn response_event(event: &VoiceEvent) -> Option<VoiceDelegationEvent> {
    if event.event_type != "response.event" {
        return None;
    }
    let nested = event.event.as_ref()?;
    let routed_delegation = event.delegation_id.clone();
    let routed_response = nested
        .response
        .as_ref()
        .map(|response| response.id.clone())
        .or_else(|| nested.response_id.clone());
    match nested.event_type.as_str() {
        "response.created" => Some(VoiceDelegationEvent::ResponseCreated {
            delegation_id: routed_delegation,
            response_id: routed_response,
        }),
        "response.output_item.done" => {
            let item = nested.item.as_ref()?;
            if item.item_type != "function_call" {
                return None;
            }
            let call_id = item.call_id.clone().filter(|value| !value.is_empty())?;
            let name = item.name.clone().filter(|value| !value.is_empty())?;
            Some(VoiceDelegationEvent::ResponseCall {
                delegation_id: routed_delegation,
                response_id: routed_response,
                call: ToolCall {
                    call_id,
                    name,
                    arguments: item.arguments.clone().unwrap_or_else(|| "{}".to_string()),
                },
            })
        }
        other => {
            let outcome = match other {
                "response.completed" => ResponseOutcome::Completed,
                "response.failed" => ResponseOutcome::Failed,
                "response.incomplete" => ResponseOutcome::Incomplete,
                "response.cancelled" => ResponseOutcome::Cancelled,
                _ => return None,
            };
            Some(VoiceDelegationEvent::ResponseFinished {
                delegation_id: routed_delegation,
                response_id: routed_response,
                outcome,
            })
        }
    }
}

enum ResponseEvent {
    Created {
        delegation_id: Option<String>,
        response_id: Option<String>,
    },
    Call {
        delegation_id: Option<String>,
        response_id: Option<String>,
        call: ToolCall,
    },
    Finished {
        delegation_id: Option<String>,
        response_id: Option<String>,
        outcome: ResponseOutcome,
    },
}

impl ResponseEvent {
    fn delegation_id(&self) -> Option<&str> {
        match self {
            Self::Created { delegation_id, .. }
            | Self::Call { delegation_id, .. }
            | Self::Finished { delegation_id, .. } => delegation_id.as_deref(),
        }
    }

    fn response_id(&self) -> Option<&str> {
        match self {
            Self::Created { response_id, .. }
            | Self::Call { response_id, .. }
            | Self::Finished { response_id, .. } => response_id.as_deref(),
        }
    }
}

fn responded_delegation(
    state: VoiceDelegationState,
    event: ResponseEvent,
) -> VoiceDelegationTransition {
    let Some(delegation) = owner(&state, event.delegation_id(), event.response_id()) else {
        return unchanged_delegation(state);
    };
    let event_response = truthy(event.response_id());
    let mut phase = delegation.phase.clone();
    if let DelegationPhase::Responding { response_id, .. } = &mut phase {
        if response_id.is_none() {
            *response_id = event_response.clone();
        }
    }

    match event {
        ResponseEvent::Created { .. } => {
            let updated = Delegation {
                phase,
                ..delegation
            };
            VoiceDelegationTransition {
                state: replace_delegation(state, updated),
                effects: Vec::new(),
            }
        }
        ResponseEvent::Call { call, .. } => {
            if state
                .delegations
                .iter()
                .any(|item| item.call_ids.contains(&call.call_id))
            {
                return unchanged_delegation(state);
            }
            let calls = match &mut phase {
                DelegationPhase::Responding { calls, .. } => calls,
                DelegationPhase::Running { .. } => {
                    return unchanged_delegation(state);
                }
            };
            calls.push(call.clone());
            let updated = Delegation {
                call_ids: {
                    let mut ids = delegation.call_ids.clone();
                    ids.push(call.call_id);
                    ids
                },
                phase,
                ..delegation
            };
            VoiceDelegationTransition {
                state: replace_delegation(state, updated),
                effects: Vec::new(),
            }
        }
        ResponseEvent::Finished { outcome, .. } => {
            let key = match event.response_id() {
                Some(id) => id.to_string(),
                None => match &phase {
                    DelegationPhase::Responding { response_id, .. } => {
                        response_id.clone().unwrap_or_default()
                    }
                    DelegationPhase::Running { .. } => String::new(),
                },
            };
            if key.is_empty() {
                return unchanged_delegation(state);
            }
            if state.finished.iter().any(|finished| finished == &key) {
                return unchanged_delegation(state);
            }
            let mut next = state;
            next.finished.push(key);
            let calls = match &phase {
                DelegationPhase::Responding { calls, .. } => calls.clone(),
                DelegationPhase::Running { .. } => Vec::new(),
            };

            // 取消、失败或失控的响应只结束自己的委派；通话继续。
            if outcome != ResponseOutcome::Completed
                || (!calls.is_empty() && delegation.rounds >= MAX_ROUNDS)
            {
                return finish_delegation(next, &delegation, FinishOutcome::Discarded);
            }
            if calls.is_empty() {
                return finish_delegation(next, &delegation, FinishOutcome::Answered);
            }

            let attempt = next.seq + 1;
            next.seq = attempt;
            let pending = calls
                .iter()
                .map(|call| call.call_id.clone())
                .collect::<Vec<_>>();
            let updated = Delegation {
                rounds: delegation.rounds + 1,
                phase: DelegationPhase::Running {
                    attempt,
                    outputs: Vec::new(),
                    pending,
                },
                ..delegation.clone()
            };
            let next = replace_delegation(next, updated);
            VoiceDelegationTransition {
                state: next,
                effects: vec![
                    VoiceDelegationEffect::Deadline {
                        id: delegation.id.clone(),
                        attempt,
                        ms: calls.len() as u64 * TOOL_TIMEOUT,
                    },
                    VoiceDelegationEffect::Round {
                        id: delegation.id.clone(),
                        attempt,
                        request: DelegationRequest {
                            id: delegation.id.clone(),
                            session_id: delegation.session_id.clone(),
                            transcript: delegation.transcript.clone(),
                        },
                        calls,
                    },
                ],
            }
        }
    }
}

// 在响应结束前终止的委派，不能让该响应自由绑定到更新的委派上。
fn abandoned(delegation: &Delegation) -> Option<String> {
    match &delegation.phase {
        DelegationPhase::Responding {
            response_id: Some(response_id),
            ..
        } => Some(response_id.clone()),
        _ => None,
    }
}

fn resume_delegation(
    mut state: VoiceDelegationState,
    mut delegation: Delegation,
    outputs: Vec<ToolOutput>,
) -> VoiceDelegationTransition {
    let attempt = state.seq + 1;
    state.seq = attempt;
    delegation.phase = DelegationPhase::Responding {
        attempt,
        response_id: None,
        calls: Vec::new(),
    };
    let id = delegation.id.clone();
    let state = replace_delegation(state, delegation);
    VoiceDelegationTransition {
        state,
        effects: vec![
            VoiceDelegationEffect::Outputs { outputs },
            VoiceDelegationEffect::Deadline {
                id,
                attempt,
                ms: RESPONSE_TIMEOUT,
            },
        ],
    }
}

// 没有委派 ID 时，响应属于已经绑定它的委派，否则属于最旧且仍在等待响应的委派。
// 正在运行工具的委派还没有请求新的响应。
fn owner(
    state: &VoiceDelegationState,
    delegation_id: Option<&str>,
    response_id: Option<&str>,
) -> Option<Delegation> {
    if let Some(id) = truthy(delegation_id) {
        return state
            .delegations
            .iter()
            .find(|item| item.id == id && is_responding(item))
            .cloned();
    }
    let response_id = truthy(response_id);
    if let Some(id) = &response_id {
        if state.finished.iter().any(|finished| finished == id) {
            return None;
        }
    }
    let waiting: Vec<&Delegation> = state
        .delegations
        .iter()
        .filter(|item| is_responding(item))
        .collect();
    match response_id {
        None => waiting.first().map(|item| (*item).clone()),
        Some(id) => waiting
            .iter()
            .find(|item| match &item.phase {
                DelegationPhase::Responding {
                    response_id: Some(current),
                    ..
                } => current == &id,
                _ => false,
            })
            .map(|item| (*item).clone())
            .or_else(|| {
                waiting
                    .iter()
                    .find(|item| {
                        matches!(
                            &item.phase,
                            DelegationPhase::Responding {
                                response_id: None,
                                ..
                            }
                        )
                    })
                    .map(|item| (*item).clone())
            }),
    }
}

fn is_responding(delegation: &Delegation) -> bool {
    matches!(delegation.phase, DelegationPhase::Responding { .. })
}

fn truthy(value: Option<&str>) -> Option<String> {
    value.filter(|text| !text.is_empty()).map(str::to_string)
}

fn replace_delegation(
    mut state: VoiceDelegationState,
    delegation: Delegation,
) -> VoiceDelegationState {
    if let Some(existing) = state
        .delegations
        .iter_mut()
        .find(|item| item.id == delegation.id)
    {
        *existing = delegation;
    }
    state
}

fn finish_delegation(
    mut state: VoiceDelegationState,
    delegation: &Delegation,
    outcome: FinishOutcome,
) -> VoiceDelegationTransition {
    state.delegations.retain(|item| item.id != delegation.id);
    VoiceDelegationTransition {
        state,
        effects: vec![VoiceDelegationEffect::Finish {
            id: delegation.id.clone(),
            outcome,
        }],
    }
}

fn unchanged_delegation(state: VoiceDelegationState) -> VoiceDelegationTransition {
    VoiceDelegationTransition {
        state,
        effects: Vec::new(),
    }
}
