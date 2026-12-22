// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 语音屏幕：持有通话、委派与回复状态机，把效果交给根视图执行。
//!
//! 对应 `packages/app/src/voice/{context.tsx,call.ts}`。根视图（`root.rs`）创建并
//! 渲染本屏幕，消费 [`VoiceOutgoing`] 并映射为传输层操作、后端命令或平台调用；
//! 传输连接结果、电平、Live 事件、工具结果、历史读取与空闲事件通过本屏幕的输入
//! 方法回传。真实 WebRTC 传输与后端语音协议接入之前，屏幕保持不可呼叫（`available`
//! 为 false）。

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use gpui::{ClickEvent, Context, IntoElement, Render, Window};
use ui::theme::Theme;

use super::machine::{
    DelegationRequest, FinishOutcome, HeardReply, ToolCall, ToolOutput, VoiceCallEffect,
    VoiceCallEvent, VoiceCallState, VoiceCallView, VoiceDelegationEffect, VoiceDelegationEvent,
    VoiceDelegationState, VoiceFailureReason, VoiceReplyEffect, VoiceReplyEvent, VoiceReplyState,
    VoiceReplyStatus, VoiceSpeaker, VoiceViewedSession, create_voice_delegation_state,
    create_voice_reply_state, delegating, has_delegation, is_connecting, is_muted,
    reply_commentary, response_event, transition_voice_call, transition_voice_delegation,
    transition_voice_reply, viewed_session, voice_call_view,
};
use super::model::{
    ReplyWatch, SentPrompt, TranscriptTail, VoiceClientEvent, VoiceConnectRequest, VoiceEvent,
    VoiceGates, WatchMessage, decode_event,
};
use super::overlay::{self, VoiceAction, VoiceOverlayActions};
use super::spec;

/// 屏幕抛给根视图的效果；根视图负责调用后端、平台和传输层。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VoiceOutgoing {
    /// 打开传输并加入语音会话；完成后调用 [`VoiceScreen::transport_connected`] 或
    /// [`VoiceScreen::transport_failed`]。连接超时由本屏幕统一调度。
    Connect {
        attempt: u64,
        server: String,
        request: VoiceConnectRequest,
        muted: bool,
        timeout_ms: u64,
    },
    /// 发送委派者指令（`session.update`）。
    Instructions { attempt: u64, instructions: String },
    /// 静音或取消静音（切换音轨并通知数据通道）。
    Mute { attempt: u64, muted: bool },
    /// 发送数据通道客户端事件（工具输出、请求响应、回复评论）。
    Send {
        attempt: u64,
        event: VoiceClientEvent,
    },
    /// 关闭掉线尝试的传输；通话保留状态供重新加入。
    Disconnect { attempt: u64 },
    /// 释放整通电话；完成后调用 [`VoiceScreen::end_settled`]。释放超时由本屏幕调度。
    Teardown { attempt: u64 },
    /// 串行执行一轮工具调用；每个调用完成后调用 [`VoiceScreen::tool_completed`]。
    RunToolRound {
        id: String,
        attempt: u64,
        request: DelegationRequest,
        calls: Vec<ToolCall>,
    },
    /// 中止指定委派正在运行的工具调用。
    AbortTools { id: String },
    /// 读取会话历史；成功调用 [`VoiceScreen::history_loaded`]，失败或超时调用
    /// [`VoiceScreen::history_failed`]。
    FetchHistory {
        attempt: u64,
        session_id: String,
        timeout_ms: u64,
    },
    /// 中止挂起的历史读取。
    AbortHistory,
}

struct CurrentSession {
    server: String,
    session: VoiceViewedSession,
}

/// 语音浮层屏幕。
pub struct VoiceScreen {
    state: VoiceCallState<()>,
    tail: TranscriptTail,
    gates: VoiceGates,
    delegations: VoiceDelegationState,
    replies: VoiceReplyState,
    watch: ReplyWatch,
    /// 每次委派通过 read_session/wait_for_session 观察到、等待确认朗读的消息。
    observed: BTreeMap<String, BTreeMap<String, Vec<String>>>,
    /// 当前传输所属的尝试；传输释放后为 None。
    connection: Option<u64>,
    /// 正在运行的委派工具轮次。
    running_tools: BTreeSet<String>,
    /// 每个委派的计时器令牌；替换或结束时旧定时器失效。
    delegation_timers: BTreeMap<String, u64>,
    /// 回复闸门/退避/读取超时的计时器令牌。
    reply_timer: u64,
    timer_seq: u64,
    current: Option<CurrentSession>,
    expanded: bool,
    available: bool,
    outgoing: Vec<VoiceOutgoing>,
}

impl VoiceScreen {
    /// 创建空闲的语音屏幕；真实传输接线前默认不可呼叫。
    pub fn new(_cx: &mut Context<Self>) -> Self {
        Self {
            state: VoiceCallState::Idle { attempt: 0 },
            tail: TranscriptTail::new(),
            gates: VoiceGates::new(),
            delegations: create_voice_delegation_state(),
            replies: create_voice_reply_state(0),
            watch: ReplyWatch::new(),
            observed: BTreeMap::new(),
            connection: None,
            running_tools: BTreeSet::new(),
            delegation_timers: BTreeMap::new(),
            reply_timer: 0,
            timer_seq: 0,
            current: None,
            expanded: false,
            available: false,
            outgoing: Vec::new(),
        }
    }

    pub fn state(&self) -> &VoiceCallState<()> {
        &self.state
    }

    pub fn reply_state(&self) -> &VoiceReplyState {
        &self.replies
    }

    pub fn delegation_state(&self) -> &VoiceDelegationState {
        &self.delegations
    }

    /// 语音浮层只读视图；不可呼叫或没有当前会话时不显示呼叫入口。
    pub fn view(&self) -> VoiceCallView {
        let mut view = voice_call_view(&self.state);
        if !self.available || self.current.is_none() {
            view.can_start = false;
        }
        view
    }

    pub fn is_available(&self) -> bool {
        self.available
    }

    /// 设置呼叫入口是否可用；需要根视图在平台麦克风、传输和后端命令就绪后打开。
    pub fn set_available(&mut self, available: bool, cx: &mut Context<Self>) {
        if self.available != available {
            self.available = available;
            cx.notify();
        }
    }

    /// 同步屏幕上显示的会话；通话中切换会话会更新委派者指令。
    pub fn sync_viewed_session(
        &mut self,
        server: String,
        session: VoiceViewedSession,
        cx: &mut Context<Self>,
    ) {
        self.current = Some(CurrentSession {
            server: server.clone(),
            session: session.clone(),
        });
        self.dispatch(VoiceCallEvent::SessionViewed { server, session }, cx);
    }

    /// 离开会话页时清除呼叫入口的会话目标；进行中的通话仍保留自己的查看会话。
    pub fn clear_viewed_session(&mut self, cx: &mut Context<Self>) {
        if self.current.take().is_some() {
            cx.notify();
        }
    }

    pub fn start(&mut self, cx: &mut Context<Self>) {
        if !self.available {
            return;
        }
        let Some(current) = self.current.as_ref() else {
            return;
        };
        let server = current.server.clone();
        let session = current.session.clone();
        self.dispatch(
            VoiceCallEvent::Start {
                server,
                ctx: (),
                session,
            },
            cx,
        );
    }

    pub fn end(&mut self, cx: &mut Context<Self>) {
        self.dispatch(VoiceCallEvent::End, cx);
    }

    pub fn toggle_mute(&mut self, cx: &mut Context<Self>) {
        self.dispatch(VoiceCallEvent::MuteToggled, cx);
    }

    pub fn rejoin(&mut self, cx: &mut Context<Self>) {
        self.dispatch(VoiceCallEvent::Rejoin, cx);
    }

    pub fn toggle_captions(&mut self, cx: &mut Context<Self>) {
        self.expanded = !self.expanded;
        cx.notify();
    }

    pub fn dispose(&mut self, cx: &mut Context<Self>) {
        self.dispatch(VoiceCallEvent::Disposed, cx);
    }

    /// 传输层完成加入后回传。
    pub fn transport_connected(&mut self, attempt: u64, cx: &mut Context<Self>) {
        self.dispatch(VoiceCallEvent::ConnectSucceeded { attempt }, cx);
    }

    /// 传输层加入失败（含麦克风拒绝、服务器不可用）后回传。
    pub fn transport_failed(
        &mut self,
        attempt: u64,
        failure: VoiceFailureReason,
        cx: &mut Context<Self>,
    ) {
        self.dispatch(VoiceCallEvent::ConnectFailed { attempt, failure }, cx);
    }

    /// 已连接或正在连接时传输关闭或发送失败后回传。
    pub fn transport_dropped(
        &mut self,
        attempt: u64,
        failure: VoiceFailureReason,
        cx: &mut Context<Self>,
    ) {
        self.dispatch(VoiceCallEvent::CallDropped { attempt, failure }, cx);
    }

    pub fn levels(&mut self, attempt: u64, mic: f64, speaker: f64, cx: &mut Context<Self>) {
        if self.current_attempt() != Some(attempt) {
            return;
        }
        let now = now_ms();
        self.gates.user(!is_muted(&self.state) && mic > 0.015, now);
        self.gates.assistant(speaker > 0.005, now);
        self.dispatch(
            VoiceCallEvent::LevelUpdated {
                attempt,
                mic,
                speaker,
            },
            cx,
        );
    }

    /// 追加一段转录增量并更新对应字幕。
    pub fn transcript(
        &mut self,
        attempt: u64,
        speaker: VoiceSpeaker,
        delta: &str,
        cx: &mut Context<Self>,
    ) {
        if self.current_attempt() != Some(attempt) {
            return;
        }
        let now = now_ms();
        let text = self.tail.append(speaker, delta, now);
        match speaker {
            VoiceSpeaker::User => self.gates.user(true, now),
            VoiceSpeaker::Assistant => self.gates.assistant(true, now),
        }
        if let Some(utterance) = self.tail.latest() {
            self.dispatch(
                VoiceCallEvent::CaptionUpdated {
                    attempt,
                    utterance,
                    speaker,
                    text,
                },
                cx,
            );
        }
    }

    /// 处理一条原始 Live 数据通道事件；返回解码结果供上层记录。
    pub fn handle_raw_event(
        &mut self,
        attempt: u64,
        raw: &str,
        cx: &mut Context<Self>,
    ) -> Option<VoiceEvent> {
        let event = decode_event(raw)?;
        self.handle_live_event(attempt, &event, cx);
        Some(event)
    }

    /// 处理已解码的 Live 事件：字幕、委派创建与委派者响应事件。
    pub fn handle_live_event(&mut self, attempt: u64, event: &VoiceEvent, cx: &mut Context<Self>) {
        if self.connection != Some(attempt) {
            return;
        }
        match event.event_type.as_str() {
            "session.input_transcript.delta" => {
                let delta = event.delta.as_deref().unwrap_or("");
                self.transcript(attempt, VoiceSpeaker::User, delta, cx);
            }
            "session.output_transcript.delta" => {
                let delta = event.delta.as_deref().unwrap_or("");
                self.transcript(attempt, VoiceSpeaker::Assistant, delta, cx);
            }
            "session.delegation.created" => {
                let Some(route) = event.delegation.as_ref() else {
                    return;
                };
                let id = route.id.clone();
                // 重复事件不能再次捕获转录：那会清掉该委派已有的预留。
                if has_delegation(&self.delegations, &id) {
                    return;
                }
                let Some(viewing) = viewed_session(&self.state).cloned() else {
                    return;
                };
                let transcript = self.tail.capture(&id);
                self.dispatch_delegation(
                    VoiceDelegationEvent::DelegationCreated {
                        id,
                        session_id: viewing.id,
                        transcript,
                    },
                    cx,
                );
            }
            "session.closed" | "error" => {
                self.transport_dropped(attempt, VoiceFailureReason::Dropped, cx);
            }
            _ => {
                if let Some(next) = response_event(event) {
                    self.dispatch_delegation(next, cx);
                }
            }
        }
    }

    /// 注册一条已发出的语音提示，供回复观察在历史读取后对账；必须在准入前调用。
    pub fn register_prompt(&mut self, prompt: SentPrompt) {
        self.watch.sent(prompt);
    }

    /// 记录某次委派通过 read_session/wait_for_session 观察到的助手消息。
    pub fn observe_tool_replies(
        &mut self,
        delegation_id: &str,
        session_id: &str,
        message_ids: &[String],
    ) {
        let entry = self
            .observed
            .entry(delegation_id.to_string())
            .or_default()
            .entry(session_id.to_string())
            .or_default();
        entry.extend(message_ids.iter().cloned());
    }

    /// 一轮中的一个工具调用完成。
    pub fn tool_completed(
        &mut self,
        id: &str,
        attempt: u64,
        session_id: String,
        output: ToolOutput,
        cx: &mut Context<Self>,
    ) {
        self.dispatch_delegation(
            VoiceDelegationEvent::ToolCompleted {
                id: id.to_string(),
                attempt,
                session_id,
                output,
            },
            cx,
        );
    }

    /// 历史读取成功；按回复观察对账后交给回复状态机。
    pub fn history_loaded(
        &mut self,
        attempt: u64,
        session_id: String,
        messages: &[WatchMessage],
        cx: &mut Context<Self>,
    ) {
        let replies = self.watch.reconcile(&session_id, messages);
        self.dispatch_reply(
            VoiceReplyEvent::FetchSucceeded {
                attempt,
                session_id,
                replies,
            },
            cx,
        );
    }

    /// 历史读取失败或超时。
    pub fn history_failed(&mut self, attempt: u64, session_id: String, cx: &mut Context<Self>) {
        self.dispatch_reply(
            VoiceReplyEvent::FetchFailed {
                attempt,
                session_id,
            },
            cx,
        );
    }

    /// 会话回到空闲；只有被回复观察跟踪的会话才会触发重新读取。
    pub fn session_idle(&mut self, session_id: &str, cx: &mut Context<Self>) {
        if !self.watch.sessions().iter().any(|id| id == session_id) {
            return;
        }
        self.dispatch_reply(
            VoiceReplyEvent::SessionsDirty {
                session_ids: vec![session_id.to_string()],
            },
            cx,
        );
    }

    /// 挂断释放完成后回传。
    pub fn end_settled(&mut self, attempt: u64, cx: &mut Context<Self>) {
        self.dispatch(VoiceCallEvent::EndSettled { attempt }, cx);
    }

    /// 挂断释放超时后回传；正常情况下由屏幕自己的超时定时器触发。
    pub fn end_timeout(&mut self, attempt: u64, cx: &mut Context<Self>) {
        self.dispatch(VoiceCallEvent::EndTimeout { attempt }, cx);
    }

    /// 取走等待根视图执行的效果。
    pub fn take_outgoing(&mut self) -> Vec<VoiceOutgoing> {
        std::mem::take(&mut self.outgoing)
    }

    fn dispatch(&mut self, event: VoiceCallEvent<()>, cx: &mut Context<Self>) {
        let transition = transition_voice_call(self.state.clone(), event);
        self.state = transition.state;
        for effect in transition.effects {
            self.perform(effect, cx);
        }
        cx.notify();
    }

    fn perform(&mut self, effect: VoiceCallEffect<()>, cx: &mut Context<Self>) {
        match effect {
            VoiceCallEffect::Connect {
                attempt,
                server,
                ctx: _,
                viewing,
                muted,
                timeout,
            } => {
                self.connection = Some(attempt);
                self.gates = VoiceGates::new();
                self.outgoing.push(VoiceOutgoing::Connect {
                    attempt,
                    server,
                    request: VoiceConnectRequest {
                        session_id: viewing.id,
                        session_title: viewing.title,
                        transcript_tail: self.tail.lines(),
                    },
                    muted,
                    timeout_ms: timeout,
                });
                self.schedule_connect_timeout(attempt, timeout, cx);
            }
            VoiceCallEffect::Activate { attempt: _, sync } => {
                if let Some(viewing) = sync {
                    self.emit_instructions(viewing);
                }
                let session_ids = self.watch.sessions();
                self.dispatch_reply(VoiceReplyEvent::CallConnected { session_ids }, cx);
            }
            VoiceCallEffect::Instructions {
                attempt: _,
                viewing,
            } => {
                self.emit_instructions(viewing);
            }
            VoiceCallEffect::Mute { attempt, muted } => {
                self.outgoing.push(VoiceOutgoing::Mute { attempt, muted });
            }
            VoiceCallEffect::Disconnect { attempt } => {
                if self.connection != Some(attempt) {
                    return;
                }
                self.release(cx);
                self.outgoing.push(VoiceOutgoing::Disconnect { attempt });
            }
            VoiceCallEffect::Teardown { attempt, timeout } => {
                self.release(cx);
                self.outgoing.push(VoiceOutgoing::Teardown { attempt });
                self.dispatch_reply(VoiceReplyEvent::Disposed, cx);
                self.tail = TranscriptTail::new();
                self.watch = ReplyWatch::new();
                self.observed.clear();
                self.gates = VoiceGates::new();
                self.schedule_end_timeout(attempt, timeout, cx);
            }
        }
    }

    /// 释放传输侧的委派与回复状态；对应 TS 的 `release()`。
    fn release(&mut self, cx: &mut Context<Self>) {
        self.connection = None;
        self.dispatch_reply(VoiceReplyEvent::CallDisconnected, cx);
        self.dispatch_delegation(VoiceDelegationEvent::CallReset, cx);
        self.invalidate_reply_timer();
    }

    fn emit_instructions(&mut self, viewing: VoiceViewedSession) {
        let Some(attempt) = self.connection else {
            return;
        };
        let instructions = spec::delegator_instructions(&viewing, &self.tail.lines());
        self.outgoing.push(VoiceOutgoing::Instructions {
            attempt,
            instructions,
        });
    }

    fn dispatch_delegation(&mut self, event: VoiceDelegationEvent, cx: &mut Context<Self>) {
        let transition = transition_voice_delegation(self.delegations.clone(), event);
        self.delegations = transition.state;
        for effect in transition.effects {
            self.perform_delegation(effect, cx);
        }
        let active = delegating(&self.delegations);
        self.dispatch_reply(
            VoiceReplyEvent::DelegationsChanged { delegating: active },
            cx,
        );
    }

    fn perform_delegation(&mut self, effect: VoiceDelegationEffect, cx: &mut Context<Self>) {
        match effect {
            VoiceDelegationEffect::Deadline { id, attempt, ms } => {
                self.schedule_delegation_deadline(id, attempt, ms, cx);
            }
            VoiceDelegationEffect::Round {
                id,
                attempt,
                request,
                calls,
            } => {
                if self.connection.is_none() {
                    return;
                }
                self.running_tools.insert(id.clone());
                self.outgoing.push(VoiceOutgoing::RunToolRound {
                    id,
                    attempt,
                    request,
                    calls,
                });
            }
            VoiceDelegationEffect::Abort { id } => {
                if self.running_tools.remove(&id) {
                    self.outgoing.push(VoiceOutgoing::AbortTools { id });
                }
            }
            VoiceDelegationEffect::Outputs { outputs } => {
                let Some(attempt) = self.connection else {
                    return;
                };
                for output in outputs {
                    self.outgoing.push(VoiceOutgoing::Send {
                        attempt,
                        event: VoiceClientEvent::FunctionCallOutput {
                            call_id: output.call_id,
                            output: output.output,
                        },
                    });
                }
                self.outgoing.push(VoiceOutgoing::Send {
                    attempt,
                    event: VoiceClientEvent::ResponseCreate,
                });
                let session_ids = self.watch.sessions();
                self.dispatch_reply(VoiceReplyEvent::SessionsDirty { session_ids }, cx);
            }
            VoiceDelegationEffect::Finish { id, outcome } => {
                self.delegation_timers.remove(&id);
                if self.running_tools.remove(&id) {
                    self.outgoing
                        .push(VoiceOutgoing::AbortTools { id: id.clone() });
                }
                match outcome {
                    FinishOutcome::Discarded => {
                        self.observed.remove(&id);
                        self.tail.release(&id);
                    }
                    FinishOutcome::Answered => {
                        let heard = self.take_answered(&id);
                        self.dispatch_reply(VoiceReplyEvent::RepliesHeard { heard }, cx);
                        self.tail.accept(&id);
                        self.gates.answer(now_ms());
                    }
                }
            }
        }
    }

    /// 标记某次委派朗读过的回复，并返回这些回复清单。
    fn take_answered(&mut self, id: &str) -> Vec<HeardReply> {
        let Some(observed) = self.observed.remove(id) else {
            return Vec::new();
        };
        let mut heard = Vec::new();
        for (session_id, message_ids) in observed {
            self.watch.heard(&session_id, &message_ids);
            for message_id in message_ids {
                heard.push(HeardReply {
                    session_id: session_id.clone(),
                    message_id,
                });
            }
        }
        heard
    }

    fn dispatch_reply(&mut self, event: VoiceReplyEvent, cx: &mut Context<Self>) {
        let transition = transition_voice_reply(self.replies.clone(), event);
        self.replies = transition.state;
        for effect in transition.effects {
            self.perform_reply(effect, cx);
        }
        cx.notify();
    }

    fn perform_reply(&mut self, effect: VoiceReplyEffect, cx: &mut Context<Self>) {
        match effect {
            VoiceReplyEffect::Fetch {
                attempt,
                session_id,
                timeout,
            } => {
                self.outgoing.push(VoiceOutgoing::FetchHistory {
                    attempt,
                    session_id: session_id.clone(),
                    timeout_ms: timeout,
                });
                self.arm_fetch_timeout(attempt, session_id, timeout, cx);
            }
            VoiceReplyEffect::FetchAbort => {
                self.invalidate_reply_timer();
                self.outgoing.push(VoiceOutgoing::AbortHistory);
            }
            VoiceReplyEffect::Hold { attempt } => {
                self.arm_gate_poll(attempt, 0, cx);
            }
            VoiceReplyEffect::Retry { attempt, ms } => {
                self.arm_reply_retry(attempt, ms, cx);
            }
            VoiceReplyEffect::WaitClear => {
                self.invalidate_reply_timer();
            }
            VoiceReplyEffect::Announce { attempt, reply } => {
                let Some(connection) = self.connection else {
                    return;
                };
                let content = reply_commentary(&reply);
                self.outgoing.push(VoiceOutgoing::Send {
                    attempt: connection,
                    event: VoiceClientEvent::CommentaryAppend { content },
                });
                self.watch
                    .heard(&reply.session_id, &[reply.message_id.clone()]);
                self.gates.released();
                self.gates.answer(now_ms());
                self.dispatch_reply(VoiceReplyEvent::AnnounceSucceeded { attempt, reply }, cx);
            }
        }
    }

    fn current_attempt(&self) -> Option<u64> {
        match &self.state {
            VoiceCallState::Connecting { attempt, .. }
            | VoiceCallState::Connected { attempt, .. }
            | VoiceCallState::Dropped { attempt, .. } => Some(*attempt),
            VoiceCallState::Idle { .. } | VoiceCallState::Ending { .. } => None,
        }
    }

    fn next_timer(&mut self) -> u64 {
        self.timer_seq = self.timer_seq.wrapping_add(1);
        self.timer_seq
    }

    fn invalidate_reply_timer(&mut self) {
        self.reply_timer = self.next_timer();
    }

    fn schedule_connect_timeout(&mut self, attempt: u64, timeout_ms: u64, cx: &mut Context<Self>) {
        let duration = Duration::from_millis(timeout_ms);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(duration).await;
            let _ = this.update(cx, |screen, cx| {
                if is_connecting(&screen.state, attempt) {
                    screen.dispatch(VoiceCallEvent::ConnectTimeout { attempt }, cx);
                }
            });
        })
        .detach();
    }

    fn schedule_end_timeout(&mut self, attempt: u64, timeout_ms: u64, cx: &mut Context<Self>) {
        let duration = Duration::from_millis(timeout_ms);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(duration).await;
            let _ = this.update(cx, |screen, cx| {
                if matches!(&screen.state, VoiceCallState::Ending { attempt: current } if *current == attempt)
                {
                    screen.dispatch(VoiceCallEvent::EndTimeout { attempt }, cx);
                }
            });
        })
        .detach();
    }

    fn schedule_delegation_deadline(
        &mut self,
        id: String,
        attempt: u64,
        timeout_ms: u64,
        cx: &mut Context<Self>,
    ) {
        let token = self.next_timer();
        self.delegation_timers.insert(id.clone(), token);
        let duration = Duration::from_millis(timeout_ms);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(duration).await;
            let _ = this.update(cx, |screen, cx| {
                if screen.delegation_timers.get(&id) != Some(&token) {
                    return;
                }
                screen.delegation_timers.remove(&id);
                let channel_open = screen.connection.is_some();
                screen.dispatch_delegation(
                    VoiceDelegationEvent::DelegationTimeout {
                        id,
                        attempt,
                        channel_open,
                    },
                    cx,
                );
            });
        })
        .detach();
    }

    fn arm_fetch_timeout(
        &mut self,
        attempt: u64,
        session_id: String,
        timeout_ms: u64,
        cx: &mut Context<Self>,
    ) {
        let token = self.next_timer();
        self.reply_timer = token;
        let duration = Duration::from_millis(timeout_ms);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(duration).await;
            let _ = this.update(cx, |screen, cx| {
                if screen.reply_timer != token {
                    return;
                }
                let matches = screen.replies.attempt == attempt
                    && matches!(
                        &screen.replies.status,
                        VoiceReplyStatus::Fetching { session_id: current }
                            if current == &session_id
                    );
                if !matches {
                    return;
                }
                screen.outgoing.push(VoiceOutgoing::AbortHistory);
                screen.dispatch_reply(
                    VoiceReplyEvent::FetchFailed {
                        attempt,
                        session_id,
                    },
                    cx,
                );
            });
        })
        .detach();
    }

    fn arm_gate_poll(&mut self, attempt: u64, delay_ms: u64, cx: &mut Context<Self>) {
        let token = self.next_timer();
        self.reply_timer = token;
        let duration = Duration::from_millis(delay_ms);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(duration).await;
            let _ = this.update(cx, |screen, cx| {
                if screen.reply_timer != token {
                    return;
                }
                if screen.replies.status != VoiceReplyStatus::Holding
                    || screen.replies.attempt != attempt
                {
                    return;
                }
                let delay = screen.gates.delay(now_ms());
                if delay <= 0 {
                    screen.dispatch_reply(VoiceReplyEvent::GateOpened { attempt }, cx);
                } else {
                    screen.arm_gate_poll(attempt, delay as u64, cx);
                }
            });
        })
        .detach();
    }

    fn arm_reply_retry(&mut self, attempt: u64, delay_ms: u64, cx: &mut Context<Self>) {
        let token = self.next_timer();
        self.reply_timer = token;
        let duration = Duration::from_millis(delay_ms);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(duration).await;
            let _ = this.update(cx, |screen, cx| {
                if screen.reply_timer != token {
                    return;
                }
                if screen.replies.status != VoiceReplyStatus::Backoff
                    || screen.replies.attempt != attempt
                {
                    return;
                }
                screen.dispatch_reply(VoiceReplyEvent::RetryDue { attempt }, cx);
            });
        })
        .detach();
    }
}

impl Render for VoiceScreen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::from_appearance(window.appearance());
        let view = self.view();
        let start: VoiceAction = Arc::new(cx.listener(|screen, _: &ClickEvent, _, cx| {
            screen.start(cx);
        }));
        let end: VoiceAction = Arc::new(cx.listener(|screen, _: &ClickEvent, _, cx| {
            screen.end(cx);
        }));
        let toggle_mute: VoiceAction = Arc::new(cx.listener(|screen, _: &ClickEvent, _, cx| {
            screen.toggle_mute(cx);
        }));
        let rejoin: VoiceAction = Arc::new(cx.listener(|screen, _: &ClickEvent, _, cx| {
            screen.rejoin(cx);
        }));
        let toggle_captions: VoiceAction =
            Arc::new(cx.listener(|screen, _: &ClickEvent, _, cx| {
                screen.toggle_captions(cx);
            }));
        let actions = VoiceOverlayActions {
            start: Some(start),
            end: Some(end),
            toggle_mute: Some(toggle_mute),
            rejoin: Some(rejoin),
            toggle_captions: Some(toggle_captions),
        };
        overlay::render_overlay_with(&theme, &view, self.expanded, &actions)
    }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}
