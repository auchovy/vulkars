// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 第二套行投影使用的 `TimelineRow` 类型。
//!
//! 结构与 `packages/session-ui/src/timeline/timeline-row.ts` 一致，并提供
//! 稳定行键与等价比较，供增量复用使用。

use serde::{Deserialize, Serialize};

use crate::message::FileDiffStatus;
use crate::turn_phase::TurnLimitKind;

/// 指向某个消息内容片段的引用。
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PartRef {
    #[serde(rename = "messageID")]
    pub message_id: String,
    #[serde(rename = "partID")]
    pub part_id: String,
}

/// 助手内容片段的分组方式。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PartGroup {
    Part {
        key: String,
        #[serde(rename = "ref")]
        reference: PartRef,
    },
    Commands {
        key: String,
        refs: Vec<PartRef>,
    },
    Context {
        key: String,
        refs: Vec<PartRef>,
    },
}

impl PartGroup {
    /// 分组键。
    pub fn key(&self) -> &str {
        match self {
            Self::Part { key, .. } | Self::Commands { key, .. } | Self::Context { key, .. } => key,
        }
    }

    /// 分组类型标签，与线上的 `type` 字段一致。
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Part { .. } => "part",
            Self::Commands { .. } => "commands",
            Self::Context { .. } => "context",
        }
    }
}

/// 助手片段之间的间距类型。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AssistantSpacing {
    Tool,
    Content,
}

/// 单步结束后记录的文件变更统计。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TurnDiffStat {
    pub file: String,
    pub status: FileDiffStatus,
    pub additions: i64,
    pub deletions: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub binary: Option<bool>,
}

/// 时间线的一行。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum TimelineRow {
    TurnGap {
        #[serde(rename = "userMessageID")]
        user_message_id: String,
    },
    UserMessage {
        #[serde(rename = "userMessageID")]
        user_message_id: String,
    },
    Shell {
        #[serde(rename = "userMessageID")]
        user_message_id: String,
        #[serde(rename = "messageID")]
        message_id: String,
    },
    Notice {
        #[serde(rename = "userMessageID")]
        user_message_id: String,
        #[serde(rename = "messageID")]
        message_id: String,
    },
    TurnDivider {
        #[serde(rename = "userMessageID")]
        user_message_id: String,
    },
    AssistantPart {
        #[serde(rename = "userMessageID")]
        user_message_id: String,
        group: PartGroup,
        #[serde(rename = "previousAssistantPart")]
        previous_assistant_part: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        spacing: Option<AssistantSpacing>,
    },
    Thinking {
        #[serde(rename = "userMessageID")]
        user_message_id: String,
        #[serde(rename = "ref")]
        reference: PartRef,
    },
    Error {
        #[serde(rename = "userMessageID")]
        user_message_id: String,
        text: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        kind: Option<TurnLimitKind>,
        #[serde(rename = "resetAt", default, skip_serializing_if = "Option::is_none")]
        reset_at: Option<i64>,
    },
    Retry {
        #[serde(rename = "userMessageID")]
        user_message_id: String,
        attempt: u32,
        message: String,
        next: i64,
    },
    CompactionQueued {
        #[serde(rename = "userMessageID")]
        user_message_id: String,
        #[serde(rename = "inboxID")]
        inbox_id: String,
    },
    TurnDiff {
        #[serde(rename = "userMessageID")]
        user_message_id: String,
        #[serde(rename = "messageID")]
        message_id: String,
        from: String,
        files: Vec<String>,
        stats: Vec<TurnDiffStat>,
    },
    Activity {
        #[serde(rename = "userMessageID")]
        user_message_id: String,
    },
}

impl TimelineRow {
    /// 行的稳定键；页面边界变化时仍尽量保持同一行身份。
    pub fn key(&self) -> String {
        match self {
            Self::TurnGap { user_message_id } => format!("turn-gap:{user_message_id}"),
            Self::UserMessage { user_message_id } => format!("user-message:{user_message_id}"),
            Self::Shell { message_id, .. } => format!("shell:{message_id}"),
            Self::Notice { message_id, .. } => format!("notice:{message_id}"),
            Self::TurnDivider { user_message_id } => format!("turn-divider:{user_message_id}"),
            Self::AssistantPart { group, .. } => {
                format!("assistant-part:{}:{}", group.kind(), group.key())
            }
            Self::Thinking {
                user_message_id, ..
            } => format!("thinking:{user_message_id}"),
            Self::Error {
                user_message_id, ..
            } => format!("error:{user_message_id}"),
            Self::Retry {
                user_message_id, ..
            } => format!("retry:{user_message_id}"),
            Self::CompactionQueued { inbox_id, .. } => format!("compaction-queued:{inbox_id}"),
            Self::TurnDiff { message_id, .. } => format!("turn-diff:{message_id}"),
            Self::Activity { .. } => "activity".to_string(),
        }
    }

    /// 行所属的用户消息 ID。
    pub fn user_message_id(&self) -> &str {
        match self {
            Self::TurnGap { user_message_id }
            | Self::UserMessage { user_message_id }
            | Self::Shell {
                user_message_id, ..
            }
            | Self::Notice {
                user_message_id, ..
            }
            | Self::TurnDivider { user_message_id }
            | Self::AssistantPart {
                user_message_id, ..
            }
            | Self::Thinking {
                user_message_id, ..
            }
            | Self::Error {
                user_message_id, ..
            }
            | Self::Retry {
                user_message_id, ..
            }
            | Self::CompactionQueued {
                user_message_id, ..
            }
            | Self::TurnDiff {
                user_message_id, ..
            }
            | Self::Activity { user_message_id } => user_message_id,
        }
    }

    /// 行携带的消息 ID；只有壳体、通知与变更摘要行有。
    pub fn message_id(&self) -> Option<&str> {
        match self {
            Self::Shell { message_id, .. } | Self::Notice { message_id, .. } => Some(message_id),
            Self::TurnDiff { message_id, .. } => Some(message_id),
            _ => None,
        }
    }

    /// 助手片段分组；只有 `AssistantPart` 行有。
    pub fn group(&self) -> Option<&PartGroup> {
        match self {
            Self::AssistantPart { group, .. } => Some(group),
            _ => None,
        }
    }

    /// 逐字段比较两行，判断是否可复用旧行对象。
    pub fn equals(left: &Self, right: &Self) -> bool {
        if left.user_message_id() != right.user_message_id() {
            return false;
        }
        match (left, right) {
            (Self::TurnGap { .. }, Self::TurnGap { .. })
            | (Self::UserMessage { .. }, Self::UserMessage { .. })
            | (Self::TurnDivider { .. }, Self::TurnDivider { .. })
            | (Self::Activity { .. }, Self::Activity { .. }) => true,
            (
                Self::Shell {
                    message_id: left_id,
                    ..
                },
                Self::Shell {
                    message_id: right_id,
                    ..
                },
            )
            | (
                Self::Notice {
                    message_id: left_id,
                    ..
                },
                Self::Notice {
                    message_id: right_id,
                    ..
                },
            ) => left_id == right_id,
            (
                Self::AssistantPart {
                    group: left_group,
                    previous_assistant_part: left_previous,
                    spacing: left_spacing,
                    ..
                },
                Self::AssistantPart {
                    group: right_group,
                    previous_assistant_part: right_previous,
                    spacing: right_spacing,
                    ..
                },
            ) => {
                left_previous == right_previous
                    && left_spacing == right_spacing
                    && same_group(left_group, right_group)
            }
            (
                Self::Thinking {
                    reference: left_ref,
                    ..
                },
                Self::Thinking {
                    reference: right_ref,
                    ..
                },
            ) => same_ref(left_ref, right_ref),
            (
                Self::Error {
                    text: left_text,
                    kind: left_kind,
                    reset_at: left_reset,
                    ..
                },
                Self::Error {
                    text: right_text,
                    kind: right_kind,
                    reset_at: right_reset,
                    ..
                },
            ) => left_text == right_text && left_kind == right_kind && left_reset == right_reset,
            (
                Self::Retry {
                    attempt: left_attempt,
                    message: left_message,
                    next: left_next,
                    ..
                },
                Self::Retry {
                    attempt: right_attempt,
                    message: right_message,
                    next: right_next,
                    ..
                },
            ) => {
                left_attempt == right_attempt
                    && left_message == right_message
                    && left_next == right_next
            }
            (
                Self::CompactionQueued {
                    inbox_id: left_inbox,
                    ..
                },
                Self::CompactionQueued {
                    inbox_id: right_inbox,
                    ..
                },
            ) => left_inbox == right_inbox,
            (
                Self::TurnDiff {
                    message_id: left_message,
                    from: left_from,
                    files: left_files,
                    ..
                },
                Self::TurnDiff {
                    message_id: right_message,
                    from: right_from,
                    files: right_files,
                    ..
                },
            ) => {
                left_message == right_message
                    && left_from == right_from
                    && left_files.len() == right_files.len()
                    && left_files
                        .iter()
                        .zip(right_files.iter())
                        .all(|(left, right)| left == right)
            }
            _ => false,
        }
    }
}

fn same_ref(left: &PartRef, right: &PartRef) -> bool {
    left.message_id == right.message_id && left.part_id == right.part_id
}

fn same_group(left: &PartGroup, right: &PartGroup) -> bool {
    if left.key() != right.key() {
        return false;
    }
    match (left, right) {
        (
            PartGroup::Part {
                reference: left_ref,
                ..
            },
            PartGroup::Part {
                reference: right_ref,
                ..
            },
        ) => same_ref(left_ref, right_ref),
        (
            PartGroup::Commands {
                refs: left_refs, ..
            },
            PartGroup::Commands {
                refs: right_refs, ..
            },
        )
        | (
            PartGroup::Context {
                refs: left_refs, ..
            },
            PartGroup::Context {
                refs: right_refs, ..
            },
        ) => {
            left_refs.len() == right_refs.len()
                && left_refs
                    .iter()
                    .zip(right_refs.iter())
                    .all(|(left, right)| same_ref(left, right))
        }
        _ => false,
    }
}
