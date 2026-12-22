// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 语音的三个纯状态机：通话、委派与回复播报。
//! 对应 Electron `packages/app/src/voice/{call-machine,machine,reply-machine}.ts`。

mod call;
mod delegation;
mod reply;

pub use self::call::*;
pub use self::delegation::*;
pub use self::reply::*;

use super::model::VoiceReply;
pub use super::model::{HeardReply, ToolCall, VoiceEvent, VoiceFailureReason, VoiceSpeaker};
