// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 语音通话、状态机、协议解码与浮层（对应 `packages/app/src/voice`）。

pub mod machine;
pub mod model;
pub mod overlay;
pub mod screen;
pub mod spec;
pub(crate) mod view;

pub use machine::{
    CONNECT_TIMEOUT, Delegation, DelegationPhase, DelegationRequest, END_TIMEOUT, FETCH_TIMEOUT,
    FinishOutcome, MAX_CAPTIONS, MAX_RETRIES, MAX_ROUNDS, RESPONSE_TIMEOUT, RETRY_DELAY,
    ResponseOutcome, TIMED_OUT, TOOL_TIMEOUT, ToolOutput, VoiceCallEffect, VoiceCallEvent,
    VoiceCallState, VoiceCallTransition, VoiceCallView, VoiceCaption, VoiceDelegationEffect,
    VoiceDelegationEvent, VoiceDelegationState, VoiceDelegationTransition, VoiceReplyEffect,
    VoiceReplyEvent, VoiceReplyState, VoiceReplyStatus, VoiceReplyTransition, VoiceViewedSession,
    create_voice_call_state, create_voice_delegation_state, create_voice_reply_state, delegating,
    has_delegation, is_connected, is_connecting, is_muted, reply_commentary, response_event,
    transition_voice_call, transition_voice_delegation, transition_voice_reply, viewed_session,
    voice_call_view,
};
pub use model::{
    HANDOFF_CONTINUED_HEADER, HANDOFF_HEADER, HANDOFF_HEADER_LAPSE, HeardReply, MessageExcerpt,
    ReplyWatch, SentPrompt, SessionSearch, ToolCall, TranscriptTail, VoiceArguments,
    VoiceClientEvent, VoiceConnectRequest, VoiceDelegationRoute, VoiceDelivery, VoiceEvent,
    VoiceFailure, VoiceFailureReason, VoiceGates, VoiceItem, VoiceModel, VoiceNestedEvent,
    VoiceReply, VoiceResponse, VoiceSpeaker, VoiceTransport, WatchMessage, WatchMessageKind,
    decode_arguments, decode_event, folder, format_handoff, match_models, message_excerpts,
    within_one_edit,
};
pub use overlay::{VoiceAction, VoiceOverlayActions, render_overlay, render_overlay_with};
pub use screen::{VoiceOutgoing, VoiceScreen};
pub use spec::{LIVE_INSTRUCTIONS, VERSION, delegator_instructions, tools};
