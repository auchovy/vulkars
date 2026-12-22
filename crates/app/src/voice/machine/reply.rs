// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use std::collections::BTreeMap;

use super::{HeardReply, VoiceReply};

/// 限制单个会话的历史读取；挂起的读取会阻塞之后的全部播报。
pub const FETCH_TIMEOUT: u64 = 15_000;

/// 失败读取的首次重试等待；之后每次翻倍。
pub const RETRY_DELAY: u64 = 1_000;

/// 一个会话在等待下一个空闲事件前，最多重试的失败读取次数。
pub const MAX_RETRIES: u32 = 4;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VoiceReplyStatus {
    Idle,
    Fetching {
        session_id: String,
    },
    /// 正在等待语音闸门放行下一条播报。
    Holding,
    Announcing,
    Backoff,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VoiceReplyState {
    pub status: VoiceReplyStatus,
    /// 每一步都取新编号，迟到的读取、计时器或播报会被忽略。
    pub attempt: u64,
    pub connected: bool,
    pub delegating: bool,
    /// 需要读取历史的会话，最旧在前。
    pub sessions: Vec<String>,
    /// 等待播报的回复，最旧在前。
    pub announcements: Vec<VoiceReply>,
    /// 每个会话连续失败的读取次数。
    pub failures: BTreeMap<String, u32>,
    /// 正在等待退避计时器的会话。
    pub retry: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VoiceReplyEvent {
    /// 通话传输已就绪；`session_ids` 是语音向其发送过工作的全部会话。
    CallConnected {
        session_ids: Vec<String>,
    },
    CallDisconnected,
    /// 委派打开期间播报等待，避免盖过它的回答。
    DelegationsChanged {
        delegating: bool,
    },
    SessionsDirty {
        session_ids: Vec<String>,
    },
    /// 某次委派把这些回复朗读了出来。
    RepliesHeard {
        heard: Vec<HeardReply>,
    },
    FetchSucceeded {
        attempt: u64,
        session_id: String,
        replies: Vec<VoiceReply>,
    },
    FetchFailed {
        attempt: u64,
        session_id: String,
    },
    GateOpened {
        attempt: u64,
    },
    RetryDue {
        attempt: u64,
    },
    AnnounceSucceeded {
        attempt: u64,
        reply: VoiceReply,
    },
    Disposed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VoiceReplyEffect {
    /// 读取会话历史；驱动层派发 `fetch.succeeded` 或 `fetch.failed`，并在 `timeout` 后判为失败。
    Fetch {
        attempt: u64,
        session_id: String,
        timeout: u64,
    },
    FetchAbort,
    /// 语音闸门放行播报后派发 `gate.opened`。
    Hold {
        attempt: u64,
    },
    /// 在 `ms` 毫秒后派发 `retry.due`。
    Retry {
        attempt: u64,
        ms: u64,
    },
    /// 取消挂起的 `hold` 或 `retry`。
    WaitClear,
    /// 把回复作为 Live 评论发送；发送完成后派发 `announce.succeeded`。
    Announce {
        attempt: u64,
        reply: VoiceReply,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VoiceReplyTransition {
    pub state: VoiceReplyState,
    pub effects: Vec<VoiceReplyEffect>,
}

pub fn create_voice_reply_state(attempt: u64) -> VoiceReplyState {
    VoiceReplyState {
        status: VoiceReplyStatus::Idle,
        attempt,
        connected: false,
        delegating: false,
        sessions: Vec::new(),
        announcements: Vec::new(),
        failures: BTreeMap::new(),
        retry: Vec::new(),
    }
}

pub fn transition_voice_reply(
    state: VoiceReplyState,
    event: VoiceReplyEvent,
) -> VoiceReplyTransition {
    match event {
        VoiceReplyEvent::CallConnected { session_ids } => {
            if state.connected {
                return dirty_reply(state, &session_ids);
            }
            let mut next = state;
            next.connected = true;
            enqueue_reply(&mut next, &session_ids);
            advance_reply(next, Vec::new())
        }
        VoiceReplyEvent::CallDisconnected => {
            if !state.connected {
                return unchanged_reply(state);
            }
            pause_reply(state, Some(false), None)
        }
        VoiceReplyEvent::DelegationsChanged { delegating } => {
            if delegating == state.delegating {
                return unchanged_reply(state);
            }
            // 评论已经在发送中；它的结果决定后续。
            if state.status == VoiceReplyStatus::Announcing {
                let mut next = state;
                next.delegating = delegating;
                return VoiceReplyTransition {
                    state: next,
                    effects: Vec::new(),
                };
            }
            if delegating {
                return pause_reply(state, None, Some(true));
            }
            let mut next = state;
            next.delegating = false;
            advance_reply(next, Vec::new())
        }
        VoiceReplyEvent::SessionsDirty { session_ids } => dirty_reply(state, &session_ids),
        VoiceReplyEvent::RepliesHeard { heard } => {
            let announcements: Vec<VoiceReply> = state
                .announcements
                .iter()
                .filter(|reply| {
                    !heard.iter().any(|item| {
                        item.session_id.as_str() == reply.session_id.as_str()
                            && item.message_id.as_str() == reply.message_id.as_str()
                    })
                })
                .cloned()
                .collect();
            if announcements.len() == state.announcements.len() {
                return unchanged_reply(state);
            }
            let was_holding = state.status == VoiceReplyStatus::Holding;
            let now_empty = announcements.is_empty();
            let mut next = state;
            next.announcements = announcements;
            if was_holding && now_empty {
                return advance_reply(next, vec![VoiceReplyEffect::WaitClear]);
            }
            VoiceReplyTransition {
                state: next,
                effects: Vec::new(),
            }
        }
        VoiceReplyEvent::FetchSucceeded {
            attempt: event_attempt,
            session_id,
            replies,
        } => {
            let matches_state = state.attempt == event_attempt
                && matches!(
                    &state.status,
                    VoiceReplyStatus::Fetching { session_id: current } if current == &session_id
                );
            if !matches_state {
                return unchanged_reply(state);
            }
            let mut next = state;
            next.failures.remove(&session_id);
            let existing = std::mem::take(&mut next.announcements);
            let additions: Vec<VoiceReply> = replies
                .into_iter()
                .filter(|reply| !existing.iter().any(|item| same_reply(item, reply)))
                .collect();
            next.announcements = existing;
            next.announcements.extend(additions);
            advance_reply(next, Vec::new())
        }
        VoiceReplyEvent::FetchFailed {
            attempt: event_attempt,
            session_id,
        } => {
            let matches_state = state.attempt == event_attempt
                && matches!(
                    &state.status,
                    VoiceReplyStatus::Fetching { session_id: current } if current == &session_id
                );
            if !matches_state {
                return unchanged_reply(state);
            }
            let mut next = state;
            next.sessions.retain(|id| id != &session_id);
            let count = next.failures.get(&session_id).copied().unwrap_or(0) + 1;
            next.failures.insert(session_id.clone(), count);
            // 失败的会话等待自己的退避；它绝不拖延其他会话的读取。
            if count <= MAX_RETRIES && !next.retry.iter().any(|id| id == &session_id) {
                next.retry.push(session_id);
            }
            advance_reply(next, Vec::new())
        }
        VoiceReplyEvent::GateOpened {
            attempt: event_attempt,
        } => {
            if state.status != VoiceReplyStatus::Holding || state.attempt != event_attempt {
                return unchanged_reply(state);
            }
            let Some(reply) = state.announcements.first().cloned() else {
                return unchanged_reply(state);
            };
            let attempt = state.attempt;
            let mut next = state;
            next.status = VoiceReplyStatus::Announcing;
            VoiceReplyTransition {
                state: next,
                effects: vec![VoiceReplyEffect::Announce { attempt, reply }],
            }
        }
        VoiceReplyEvent::RetryDue {
            attempt: event_attempt,
        } => {
            if state.status != VoiceReplyStatus::Backoff || state.attempt != event_attempt {
                return unchanged_reply(state);
            }
            let mut next = state;
            let retry = std::mem::take(&mut next.retry);
            for id in retry {
                if !next.sessions.iter().any(|existing| existing == &id) {
                    next.sessions.push(id);
                }
            }
            advance_reply(next, Vec::new())
        }
        VoiceReplyEvent::AnnounceSucceeded {
            attempt: event_attempt,
            reply,
        } => {
            // 已发送的回复即使通话随后暂停也算听到，绝不能再次播报。
            let announcements: Vec<VoiceReply> = state
                .announcements
                .iter()
                .filter(|item| !same_reply(item, &reply))
                .cloned()
                .collect();
            let removed = announcements.len() != state.announcements.len();
            if state.status == VoiceReplyStatus::Announcing && state.attempt == event_attempt {
                let mut next = state;
                next.announcements = announcements;
                return advance_reply(next, Vec::new());
            }
            if !removed {
                return unchanged_reply(state);
            }
            let mut next = state;
            next.announcements = announcements;
            VoiceReplyTransition {
                state: next,
                effects: Vec::new(),
            }
        }
        VoiceReplyEvent::Disposed => {
            let effects = stop_reply(&state);
            VoiceReplyTransition {
                state: create_voice_reply_state(state.attempt + 1),
                effects,
            }
        }
    }
}

/// 每条回复只做一次有界追加，归因随内容一起送出，并保持在 Live 的 500 token 追加限制内。
pub fn reply_commentary(reply: &VoiceReply) -> String {
    let replaced = replace_code_blocks(&reply.text);
    let text: String = replaced.chars().take(800).collect();
    let title: String = reply.title.chars().take(100).collect();
    let instruction: String = reply.instruction.chars().take(100).collect();
    let title = serde_json::to_string(&title).unwrap_or_else(|_| "\"\"".to_string());
    let instruction = serde_json::to_string(&instruction).unwrap_or_else(|_| "\"\"".to_string());
    format!("Result from session {title}, request {instruction}: {text}")
}

fn replace_code_blocks(text: &str) -> String {
    let mut output = String::new();
    let mut rest = text;
    while let Some(start) = rest.find("```") {
        output.push_str(&rest[..start]);
        let after = &rest[start + 3..];
        match after.find("```") {
            Some(end) => {
                output.push_str("[code in session]");
                rest = &after[end + 3..];
            }
            None => {
                output.push_str(&rest[start..]);
                return output;
            }
        }
    }
    output.push_str(rest);
    output
}

/// 没有正在运行的任务时开始下一步：先播报，再读取，最后重试。
fn advance_reply(
    mut next: VoiceReplyState,
    mut effects: Vec<VoiceReplyEffect>,
) -> VoiceReplyTransition {
    if !next.connected || next.delegating {
        next.status = VoiceReplyStatus::Idle;
        return VoiceReplyTransition {
            state: next,
            effects,
        };
    }
    let attempt = next.attempt + 1;
    if !next.announcements.is_empty() {
        next.attempt = attempt;
        next.status = VoiceReplyStatus::Holding;
        effects.push(VoiceReplyEffect::Hold { attempt });
        return VoiceReplyTransition {
            state: next,
            effects,
        };
    }
    if let Some(session_id) = next.sessions.first().cloned().filter(|id| !id.is_empty()) {
        next.sessions.remove(0);
        next.attempt = attempt;
        next.status = VoiceReplyStatus::Fetching {
            session_id: session_id.clone(),
        };
        effects.push(VoiceReplyEffect::Fetch {
            attempt,
            session_id,
            timeout: FETCH_TIMEOUT,
        });
        return VoiceReplyTransition {
            state: next,
            effects,
        };
    }
    if !next.retry.is_empty() {
        let failures = next
            .retry
            .iter()
            .map(|id| next.failures.get(id).copied().unwrap_or(1))
            .min()
            .unwrap_or(1);
        next.attempt = attempt;
        next.status = VoiceReplyStatus::Backoff;
        effects.push(VoiceReplyEffect::Retry {
            attempt,
            ms: RETRY_DELAY * 2u64.pow(failures.saturating_sub(1)),
        });
        return VoiceReplyTransition {
            state: next,
            effects,
        };
    }
    next.status = VoiceReplyStatus::Idle;
    VoiceReplyTransition {
        state: next,
        effects,
    }
}

fn dirty_reply(mut state: VoiceReplyState, session_ids: &[String]) -> VoiceReplyTransition {
    let sessions_len = state.sessions.len();
    let retry_len = state.retry.len();
    let failures_len = state.failures.len();
    enqueue_reply(&mut state, session_ids);
    if state.sessions.len() == sessions_len
        && state.retry.len() == retry_len
        && state.failures.len() == failures_len
    {
        return unchanged_reply(state);
    }
    if state.status == VoiceReplyStatus::Idle {
        return advance_reply(state, Vec::new());
    }
    // 健康的会话立即读取，而不是排在另一个会话的退避之后。
    if state.status == VoiceReplyStatus::Backoff {
        return advance_reply(state, vec![VoiceReplyEffect::WaitClear]);
    }
    VoiceReplyTransition {
        state,
        effects: Vec::new(),
    }
}

/// 新的空闲事件会清除会话的失败记录；正在读取的会话会在其后再次读取。
fn enqueue_reply(state: &mut VoiceReplyState, session_ids: &[String]) {
    for id in session_ids {
        if !state.sessions.iter().any(|existing| existing == id) {
            state.sessions.push(id.clone());
        }
    }
    for id in session_ids {
        state.failures.remove(id);
    }
    state
        .retry
        .retain(|id| !session_ids.iter().any(|session| session == id));
}

fn pause_reply(
    state: VoiceReplyState,
    connected: Option<bool>,
    delegating: Option<bool>,
) -> VoiceReplyTransition {
    let interrupted = match &state.status {
        VoiceReplyStatus::Fetching { session_id } => Some(session_id.clone()),
        _ => None,
    };
    let effects = stop_reply(&state);
    let mut next = state;
    next.status = VoiceReplyStatus::Idle;
    next.attempt += 1;
    if let Some(connected) = connected {
        next.connected = connected;
    }
    if let Some(delegating) = delegating {
        next.delegating = delegating;
    }
    // 被打断的读取在通话重新可以播报后从头开始。
    if let Some(session_id) = interrupted {
        next.sessions.insert(0, session_id);
    }
    VoiceReplyTransition {
        state: next,
        effects,
    }
}

fn stop_reply(state: &VoiceReplyState) -> Vec<VoiceReplyEffect> {
    match &state.status {
        VoiceReplyStatus::Fetching { .. } => vec![VoiceReplyEffect::FetchAbort],
        VoiceReplyStatus::Holding | VoiceReplyStatus::Backoff => vec![VoiceReplyEffect::WaitClear],
        VoiceReplyStatus::Idle | VoiceReplyStatus::Announcing => Vec::new(),
    }
}

fn same_reply(a: &VoiceReply, b: &VoiceReply) -> bool {
    a.session_id == b.session_id && a.message_id == b.message_id
}

fn unchanged_reply(state: VoiceReplyState) -> VoiceReplyTransition {
    VoiceReplyTransition {
        state,
        effects: Vec::new(),
    }
}
