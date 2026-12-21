// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 会话头（对应 `packages/app/src/session/session-identity-header.tsx`
//! 与 `header/session-header-actions.tsx`）。
//!
//! 展示会话标题、运行状态、token 用量与常用操作按钮；按钮可用性沿用
//! [`commands`](super::commands) 的规则，点击后统一交给 [`Screen`](crate::session::Screen) 派发。

use protocol::session::SessionStatus;
use ui::session::header::{HeaderActionView, HeaderUsageView, HeaderView};
use ui::widgets::{self, ButtonVariant};

use super::commands::{CommandContext, CommandId, is_enabled};
use super::model::{ExecutionState, SessionModel};

/// 顶部操作区的命令按钮顺序。
pub const HEADER_COMMANDS: [CommandId; 5] = [
    CommandId::Fork,
    CommandId::Export,
    CommandId::Pin,
    CommandId::CopySessionId,
    CommandId::ToggleAutoApprove,
];

/// 标题为空时使用的中文占位。
pub fn session_title(model: &SessionModel) -> String {
    model
        .info
        .as_ref()
        .and_then(|info| info.title.as_deref())
        .map(str::trim)
        .filter(|title| !title.is_empty())
        .unwrap_or("新会话")
        .to_owned()
}

/// 状态标签：返回文案与徽章样式。
pub fn status_badge(model: &SessionModel) -> (String, widgets::BadgeVariant) {
    match &model.status {
        SessionStatus::Busy => ("运行中".to_owned(), widgets::BadgeVariant::Accent),
        SessionStatus::Retry { attempt, .. } => (
            format!("重试 {attempt}"),
            widgets::BadgeVariant::Neutral,
        ),
        SessionStatus::Idle => match &model.execution {
            ExecutionState::Failed(_) => ("失败".to_owned(), widgets::BadgeVariant::Neutral),
            ExecutionState::Interrupted(_) => ("已中断".to_owned(), widgets::BadgeVariant::Neutral),
            ExecutionState::Succeeded => ("已完成".to_owned(), widgets::BadgeVariant::Neutral),
            ExecutionState::Running => ("运行中".to_owned(), widgets::BadgeVariant::Accent),
            ExecutionState::Idle => ("空闲".to_owned(), widgets::BadgeVariant::Subtle),
        },
    }
}

/// 把会话头状态投影成渲染视图片段。
///
/// `title`、`status_label` 与 `actions` 的生命周期长于返回视图，由调用方持有。
pub fn view<'a>(
    model: &SessionModel,
    title: &'a str,
    status_label: &'a str,
    status_variant: widgets::BadgeVariant,
    actions: &'a [HeaderActionView<'a>],
) -> HeaderView<'a> {
    HeaderView {
        title,
        status_label,
        status_variant,
        usage: (model.usage.input_tokens != 0 || model.usage.output_tokens != 0).then_some(
            HeaderUsageView {
                input_tokens: model.usage.input_tokens,
                output_tokens: model.usage.output_tokens,
            },
        ),
        reverted: model.revert_message_id.is_some(),
        actions,
    }
}

/// 按 [`HEADER_COMMANDS`] 顺序投影顶部操作按钮。
pub fn action_views(context: &CommandContext) -> [HeaderActionView<'static>; HEADER_COMMANDS.len()] {
    HEADER_COMMANDS.map(|id| {
        let enabled = is_enabled(id, context);
        let (label, variant) = match id {
            CommandId::ToggleAutoApprove => {
                if context.auto_approve {
                    ("自动批准：开", ButtonVariant::Primary)
                } else {
                    ("自动批准", ButtonVariant::Secondary)
                }
            }
            CommandId::Pin => {
                if context.pinned {
                    ("取消置顶", ButtonVariant::Primary)
                } else {
                    ("置顶", ButtonVariant::Secondary)
                }
            }
            _ => (header_label(id), ButtonVariant::Secondary),
        };
        HeaderActionView {
            id: id.as_str(),
            label,
            variant,
            enabled,
        }
    })
}

fn header_label(id: CommandId) -> &'static str {
    match id {
        CommandId::Fork => "分叉",
        CommandId::Export => "导出",
        CommandId::Pin => "置顶",
        CommandId::CopySessionId => "复制 ID",
        CommandId::ToggleAutoApprove => "自动批准",
        _ => "操作",
    }
}
