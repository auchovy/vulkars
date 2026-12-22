// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

// ---------------------------------------------------------------------------
// 通话状态机（call-machine.ts）
// ---------------------------------------------------------------------------

use super::{VoiceFailureReason, VoiceSpeaker};

/// 限制模块加载、麦克风授权、活跃通话 IPC 与 WebRTC 加入的总时长；高于加入自身的 35 秒超时。
pub const CONNECT_TIMEOUT: u64 = 45_000;

/// 限制拆除时长，之后才能再次呼叫；高于传输层 1 秒的关闭握手。
pub const END_TIMEOUT: u64 = 2_000;

/// 面板里保留的最多字幕条数。
pub const MAX_CAPTIONS: usize = 4;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VoiceCaption {
    pub utterance: u64,
    pub speaker: VoiceSpeaker,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VoiceViewedSession {
    pub id: String,
    pub title: Option<String>,
}

/// 通话从呼叫到挂断期间跨掉线、重新加入保留的数据。
struct CallSeed<TCtx> {
    attempt: u64,
    server: String,
    ctx: TCtx,
    viewing: VoiceViewedSession,
    muted: bool,
    captions: Vec<VoiceCaption>,
}

/// 一次语音通话的生命周期。
#[derive(Clone, Debug, PartialEq)]
pub enum VoiceCallState<TCtx = ()> {
    Idle {
        attempt: u64,
    },
    /// `joined` 是交给后端的会话；连接中切换导航时，连接成功后同步过去。
    Connecting {
        attempt: u64,
        server: String,
        ctx: TCtx,
        viewing: VoiceViewedSession,
        joined: VoiceViewedSession,
        muted: bool,
        captions: Vec<VoiceCaption>,
    },
    Connected {
        attempt: u64,
        server: String,
        ctx: TCtx,
        viewing: VoiceViewedSession,
        muted: bool,
        captions: Vec<VoiceCaption>,
        level: f64,
    },
    Dropped {
        attempt: u64,
        server: String,
        ctx: TCtx,
        viewing: VoiceViewedSession,
        muted: bool,
        captions: Vec<VoiceCaption>,
        failure: VoiceFailureReason,
    },
    /// 已按下挂断；在上一通电话的音频与 IPC 释放之前，呼叫保持不可用。
    Ending {
        attempt: u64,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub enum VoiceCallEvent<TCtx = ()> {
    Start {
        server: String,
        ctx: TCtx,
        session: VoiceViewedSession,
    },
    Rejoin,
    End,
    Disposed,
    MuteToggled,
    SessionViewed {
        server: String,
        session: VoiceViewedSession,
    },
    ConnectSucceeded {
        attempt: u64,
    },
    ConnectFailed {
        attempt: u64,
        failure: VoiceFailureReason,
    },
    ConnectTimeout {
        attempt: u64,
    },
    /// 传输关闭，或在它上面发送失败。
    CallDropped {
        attempt: u64,
        failure: VoiceFailureReason,
    },
    LevelUpdated {
        attempt: u64,
        mic: f64,
        speaker: f64,
    },
    CaptionUpdated {
        attempt: u64,
        utterance: u64,
        speaker: VoiceSpeaker,
        text: String,
    },
    EndSettled {
        attempt: u64,
    },
    EndTimeout {
        attempt: u64,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub enum VoiceCallEffect<TCtx = ()> {
    /// 打开传输；驱动层派发 `connect.succeeded` 或 `connect.failed`，并在 `timeout` 后派发 `connect.timeout`。
    Connect {
        attempt: u64,
        server: String,
        ctx: TCtx,
        viewing: VoiceViewedSession,
        muted: bool,
        timeout: u64,
    },
    /// 传输已就绪；`sync` 是连接期间用户切到的会话。
    Activate {
        attempt: u64,
        sync: Option<VoiceViewedSession>,
    },
    Instructions {
        attempt: u64,
        viewing: VoiceViewedSession,
    },
    Mute {
        attempt: u64,
        muted: bool,
    },
    /// 关闭掉线尝试的传输；通话保留无委派的状态供重新加入使用。
    Disconnect {
        attempt: u64,
    },
    /// 释放整通电话；完成后派发 `end.settled`，或在 `timeout` 后派发 `end.timeout`。
    Teardown {
        attempt: u64,
        timeout: u64,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct VoiceCallTransition<TCtx = ()> {
    pub state: VoiceCallState<TCtx>,
    pub effects: Vec<VoiceCallEffect<TCtx>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct VoiceCallView {
    pub can_start: bool,
    pub panel_open: bool,
    pub connecting: bool,
    pub can_mute: bool,
    pub can_rejoin: bool,
    pub muted: bool,
    pub level: f64,
    pub title: String,
    pub failure: Option<VoiceFailureReason>,
    pub captions: Vec<VoiceCaption>,
    pub latest_caption: Option<VoiceCaption>,
}

pub fn create_voice_call_state<TCtx>() -> VoiceCallState<TCtx> {
    VoiceCallState::Idle { attempt: 0 }
}

pub fn transition_voice_call<TCtx: Clone>(
    state: VoiceCallState<TCtx>,
    event: VoiceCallEvent<TCtx>,
) -> VoiceCallTransition<TCtx> {
    match event {
        VoiceCallEvent::Start {
            server,
            ctx,
            session,
        } => {
            let VoiceCallState::Idle { attempt } = &state else {
                return unchanged_call(state);
            };
            connect_call(CallSeed {
                attempt: attempt + 1,
                server,
                ctx,
                viewing: session,
                muted: false,
                captions: Vec::new(),
            })
        }
        VoiceCallEvent::Rejoin => match state {
            VoiceCallState::Dropped {
                attempt,
                server,
                ctx,
                viewing,
                muted,
                captions,
                failure: _,
            } => connect_call(CallSeed {
                attempt: attempt + 1,
                server,
                ctx,
                viewing,
                muted,
                captions,
            }),
            other => unchanged_call(other),
        },
        VoiceCallEvent::End => match state {
            other @ (VoiceCallState::Idle { .. } | VoiceCallState::Ending { .. }) => {
                unchanged_call(other)
            }
            other => {
                let attempt = active_attempt(&other).unwrap_or(0) + 1;
                VoiceCallTransition {
                    state: VoiceCallState::Ending { attempt },
                    effects: vec![VoiceCallEffect::Teardown {
                        attempt,
                        timeout: END_TIMEOUT,
                    }],
                }
            }
        },
        VoiceCallEvent::Disposed => match state {
            other @ VoiceCallState::Idle { .. } => unchanged_call(other),
            VoiceCallState::Ending { attempt } => VoiceCallTransition {
                state: VoiceCallState::Idle {
                    attempt: attempt + 1,
                },
                effects: Vec::new(),
            },
            other => {
                let attempt = active_attempt(&other).unwrap_or(0) + 1;
                VoiceCallTransition {
                    state: VoiceCallState::Idle { attempt },
                    effects: vec![VoiceCallEffect::Teardown {
                        attempt,
                        timeout: END_TIMEOUT,
                    }],
                }
            }
        },
        VoiceCallEvent::EndSettled {
            attempt: event_attempt,
        }
        | VoiceCallEvent::EndTimeout {
            attempt: event_attempt,
        } => match state {
            VoiceCallState::Ending { attempt } if attempt == event_attempt => VoiceCallTransition {
                state: VoiceCallState::Idle { attempt },
                effects: Vec::new(),
            },
            other => unchanged_call(other),
        },
        VoiceCallEvent::SessionViewed { server, session } => {
            let blocked = match &state {
                VoiceCallState::Idle { .. } | VoiceCallState::Ending { .. } => true,
                VoiceCallState::Connecting {
                    server: current,
                    viewing,
                    ..
                }
                | VoiceCallState::Connected {
                    server: current,
                    viewing,
                    ..
                }
                | VoiceCallState::Dropped {
                    server: current,
                    viewing,
                    ..
                } => current != &server || same_session(viewing, &session),
            };
            if blocked {
                return unchanged_call(state);
            }
            match state {
                VoiceCallState::Connected {
                    attempt,
                    server: current_server,
                    ctx,
                    viewing: _,
                    muted,
                    captions,
                    level,
                } => VoiceCallTransition {
                    state: VoiceCallState::Connected {
                        attempt,
                        server: current_server,
                        ctx,
                        viewing: session.clone(),
                        muted,
                        captions,
                        level,
                    },
                    effects: vec![VoiceCallEffect::Instructions {
                        attempt,
                        viewing: session,
                    }],
                },
                VoiceCallState::Connecting {
                    attempt,
                    server: current_server,
                    ctx,
                    viewing: _,
                    joined,
                    muted,
                    captions,
                } => VoiceCallTransition {
                    state: VoiceCallState::Connecting {
                        attempt,
                        server: current_server,
                        ctx,
                        viewing: session,
                        joined,
                        muted,
                        captions,
                    },
                    effects: Vec::new(),
                },
                VoiceCallState::Dropped {
                    attempt,
                    server: current_server,
                    ctx,
                    viewing: _,
                    muted,
                    captions,
                    failure,
                } => VoiceCallTransition {
                    state: VoiceCallState::Dropped {
                        attempt,
                        server: current_server,
                        ctx,
                        viewing: session,
                        muted,
                        captions,
                        failure,
                    },
                    effects: Vec::new(),
                },
                other => unchanged_call(other),
            }
        }
        VoiceCallEvent::MuteToggled => match state {
            VoiceCallState::Connected {
                attempt,
                server,
                ctx,
                viewing,
                muted,
                captions,
                level,
            } => {
                let next_muted = !muted;
                VoiceCallTransition {
                    state: VoiceCallState::Connected {
                        attempt,
                        server,
                        ctx,
                        viewing,
                        muted: next_muted,
                        captions,
                        level,
                    },
                    effects: vec![VoiceCallEffect::Mute {
                        attempt,
                        muted: next_muted,
                    }],
                }
            }
            other => unchanged_call(other),
        },
        VoiceCallEvent::ConnectSucceeded {
            attempt: event_attempt,
        } => {
            let Some(current) = active_attempt(&state) else {
                return unchanged_call(state);
            };
            if current != event_attempt {
                return unchanged_call(state);
            }
            match state {
                VoiceCallState::Connecting {
                    attempt,
                    server,
                    ctx,
                    viewing,
                    joined,
                    muted,
                    captions,
                } => {
                    let sync = if same_session(&joined, &viewing) {
                        None
                    } else {
                        Some(viewing.clone())
                    };
                    VoiceCallTransition {
                        state: VoiceCallState::Connected {
                            attempt,
                            server,
                            ctx,
                            viewing,
                            muted,
                            captions,
                            level: 0.0,
                        },
                        effects: vec![VoiceCallEffect::Activate { attempt, sync }],
                    }
                }
                other => unchanged_call(other),
            }
        }
        VoiceCallEvent::ConnectFailed {
            attempt: event_attempt,
            failure,
        } => {
            let Some(current) = active_attempt(&state) else {
                return unchanged_call(state);
            };
            if current != event_attempt {
                return unchanged_call(state);
            }
            if matches!(&state, VoiceCallState::Connecting { .. }) {
                drop_call(state, failure)
            } else {
                unchanged_call(state)
            }
        }
        VoiceCallEvent::ConnectTimeout {
            attempt: event_attempt,
        } => {
            let Some(current) = active_attempt(&state) else {
                return unchanged_call(state);
            };
            if current != event_attempt {
                return unchanged_call(state);
            }
            if matches!(&state, VoiceCallState::Connecting { .. }) {
                drop_call(state, VoiceFailureReason::Connection)
            } else {
                unchanged_call(state)
            }
        }
        VoiceCallEvent::CallDropped {
            attempt: event_attempt,
            failure,
        } => {
            let Some(current) = active_attempt(&state) else {
                return unchanged_call(state);
            };
            if current != event_attempt {
                return unchanged_call(state);
            }
            // 第一个失败胜出：它引起的关闭会让加入与后续发送也失败。
            if matches!(&state, VoiceCallState::Dropped { .. }) {
                return unchanged_call(state);
            }
            drop_call(state, failure)
        }
        VoiceCallEvent::LevelUpdated {
            attempt: event_attempt,
            mic,
            speaker,
        } => {
            let Some(current) = active_attempt(&state) else {
                return unchanged_call(state);
            };
            if current != event_attempt {
                return unchanged_call(state);
            }
            let VoiceCallState::Connected { muted, level, .. } = &state else {
                return unchanged_call(state);
            };
            let next_level = {
                let raw = if *muted { speaker } else { mic.max(speaker) };
                (raw * 5.0).min(1.0)
            };
            if next_level == *level {
                return unchanged_call(state);
            }
            let VoiceCallState::Connected {
                attempt,
                server,
                ctx,
                viewing,
                muted,
                captions,
                level: _,
            } = state
            else {
                unreachable!("上面已确认处于已连接状态");
            };
            VoiceCallTransition {
                state: VoiceCallState::Connected {
                    attempt,
                    server,
                    ctx,
                    viewing,
                    muted,
                    captions,
                    level: next_level,
                },
                effects: Vec::new(),
            }
        }
        VoiceCallEvent::CaptionUpdated {
            attempt: event_attempt,
            utterance,
            speaker,
            text,
        } => {
            let Some(current) = active_attempt(&state) else {
                return unchanged_call(state);
            };
            if current != event_attempt {
                return unchanged_call(state);
            }
            let captions = match &state {
                VoiceCallState::Connecting { captions, .. }
                | VoiceCallState::Connected { captions, .. } => captions.clone(),
                _ => return unchanged_call(state),
            };
            if text.is_empty() {
                return unchanged_call(state);
            }
            if let Some(last) = captions.last() {
                if last.utterance == utterance {
                    if last.text == text {
                        return unchanged_call(state);
                    }
                    let mut next_captions = captions.clone();
                    if let Some(last) = next_captions.last_mut() {
                        last.text = text;
                    }
                    return VoiceCallTransition {
                        state: replace_captions(state, next_captions),
                        effects: Vec::new(),
                    };
                }
            }
            let mut next_captions = captions.clone();
            next_captions.push(VoiceCaption {
                utterance,
                speaker,
                text,
            });
            if next_captions.len() > MAX_CAPTIONS {
                let excess = next_captions.len() - MAX_CAPTIONS;
                next_captions.drain(0..excess);
            }
            VoiceCallTransition {
                state: replace_captions(state, next_captions),
                effects: Vec::new(),
            }
        }
    }
}

pub fn voice_call_view<TCtx>(state: &VoiceCallState<TCtx>) -> VoiceCallView {
    match state {
        VoiceCallState::Idle { .. } | VoiceCallState::Ending { .. } => VoiceCallView {
            can_start: matches!(state, VoiceCallState::Idle { .. }),
            panel_open: false,
            connecting: false,
            can_mute: false,
            can_rejoin: false,
            muted: false,
            level: 0.0,
            title: String::new(),
            failure: None,
            captions: Vec::new(),
            latest_caption: None,
        },
        VoiceCallState::Connecting {
            viewing,
            muted,
            captions,
            ..
        } => {
            let captions = captions.clone();
            let latest_caption = captions.last().cloned();
            VoiceCallView {
                can_start: false,
                panel_open: true,
                connecting: true,
                can_mute: false,
                can_rejoin: false,
                muted: *muted,
                level: 0.0,
                title: title_of(viewing),
                failure: None,
                captions,
                latest_caption,
            }
        }
        VoiceCallState::Connected {
            viewing,
            muted,
            captions,
            level,
            ..
        } => {
            let captions = captions.clone();
            let latest_caption = captions.last().cloned();
            VoiceCallView {
                can_start: false,
                panel_open: true,
                connecting: false,
                can_mute: true,
                can_rejoin: false,
                muted: *muted,
                level: *level,
                title: title_of(viewing),
                failure: None,
                captions,
                latest_caption,
            }
        }
        VoiceCallState::Dropped {
            viewing,
            muted,
            captions,
            failure,
            ..
        } => {
            let captions = captions.clone();
            let latest_caption = captions.last().cloned();
            VoiceCallView {
                can_start: false,
                panel_open: true,
                connecting: false,
                can_mute: false,
                can_rejoin: true,
                muted: *muted,
                level: 0.0,
                title: title_of(viewing),
                failure: Some(*failure),
                captions,
                latest_caption,
            }
        }
    }
}

/// 通话打开期间，语音视为正在屏幕上展示的会话。
pub fn viewed_session<TCtx>(state: &VoiceCallState<TCtx>) -> Option<&VoiceViewedSession> {
    match state {
        VoiceCallState::Idle { .. } | VoiceCallState::Ending { .. } => None,
        VoiceCallState::Connecting { viewing, .. }
        | VoiceCallState::Connected { viewing, .. }
        | VoiceCallState::Dropped { viewing, .. } => Some(viewing),
    }
}

pub fn is_muted<TCtx>(state: &VoiceCallState<TCtx>) -> bool {
    match state {
        VoiceCallState::Connecting { muted, .. }
        | VoiceCallState::Connected { muted, .. }
        | VoiceCallState::Dropped { muted, .. } => *muted,
        VoiceCallState::Idle { .. } | VoiceCallState::Ending { .. } => false,
    }
}

pub fn is_connecting<TCtx>(state: &VoiceCallState<TCtx>, attempt: u64) -> bool {
    matches!(state, VoiceCallState::Connecting { attempt: current, .. } if *current == attempt)
}

pub fn is_connected<TCtx>(state: &VoiceCallState<TCtx>) -> bool {
    matches!(state, VoiceCallState::Connected { .. })
}

fn title_of(viewing: &VoiceViewedSession) -> String {
    viewing.title.clone().unwrap_or_else(|| viewing.id.clone())
}

fn same_session(a: &VoiceViewedSession, b: &VoiceViewedSession) -> bool {
    a.id == b.id && a.title == b.title
}

fn active_attempt<TCtx>(state: &VoiceCallState<TCtx>) -> Option<u64> {
    match state {
        VoiceCallState::Idle { .. } | VoiceCallState::Ending { .. } => None,
        VoiceCallState::Connecting { attempt, .. }
        | VoiceCallState::Connected { attempt, .. }
        | VoiceCallState::Dropped { attempt, .. } => Some(*attempt),
    }
}

fn connect_call<TCtx: Clone>(seed: CallSeed<TCtx>) -> VoiceCallTransition<TCtx> {
    let CallSeed {
        attempt,
        server,
        ctx,
        viewing,
        muted,
        captions,
    } = seed;
    let joined = viewing.clone();
    VoiceCallTransition {
        state: VoiceCallState::Connecting {
            attempt,
            server: server.clone(),
            ctx: ctx.clone(),
            viewing: viewing.clone(),
            joined,
            muted,
            captions,
        },
        effects: vec![VoiceCallEffect::Connect {
            attempt,
            server,
            ctx,
            viewing,
            muted,
            timeout: CONNECT_TIMEOUT,
        }],
    }
}

fn drop_call<TCtx>(
    state: VoiceCallState<TCtx>,
    failure: VoiceFailureReason,
) -> VoiceCallTransition<TCtx> {
    match state {
        VoiceCallState::Connecting {
            attempt,
            server,
            ctx,
            viewing,
            muted,
            captions,
            ..
        } => VoiceCallTransition {
            state: VoiceCallState::Dropped {
                attempt,
                server,
                ctx,
                viewing,
                muted,
                captions,
                failure,
            },
            effects: vec![VoiceCallEffect::Disconnect { attempt }],
        },
        VoiceCallState::Connected {
            attempt,
            server,
            ctx,
            viewing,
            muted,
            captions,
            ..
        } => VoiceCallTransition {
            state: VoiceCallState::Dropped {
                attempt,
                server,
                ctx,
                viewing,
                muted,
                captions,
                failure,
            },
            effects: vec![VoiceCallEffect::Disconnect { attempt }],
        },
        other => unchanged_call(other),
    }
}

fn replace_captions<TCtx>(
    state: VoiceCallState<TCtx>,
    captions: Vec<VoiceCaption>,
) -> VoiceCallState<TCtx> {
    match state {
        VoiceCallState::Connecting {
            attempt,
            server,
            ctx,
            viewing,
            joined,
            muted,
            ..
        } => VoiceCallState::Connecting {
            attempt,
            server,
            ctx,
            viewing,
            joined,
            muted,
            captions,
        },
        VoiceCallState::Connected {
            attempt,
            server,
            ctx,
            viewing,
            muted,
            level,
            ..
        } => VoiceCallState::Connected {
            attempt,
            server,
            ctx,
            viewing,
            muted,
            captions,
            level,
        },
        VoiceCallState::Dropped {
            attempt,
            server,
            ctx,
            viewing,
            muted,
            failure,
            ..
        } => VoiceCallState::Dropped {
            attempt,
            server,
            ctx,
            viewing,
            muted,
            captions,
            failure,
        },
        other => other,
    }
}

fn unchanged_call<TCtx>(state: VoiceCallState<TCtx>) -> VoiceCallTransition<TCtx> {
    VoiceCallTransition {
        state,
        effects: Vec::new(),
    }
}
