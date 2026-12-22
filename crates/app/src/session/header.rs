// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 会话标题与运行状态徽章文案（对应 `packages/app/src/session/session-identity-header.tsx`）。

use protocol::session::SessionStatus;
use ui::widgets;

use super::model::{ExecutionState, SessionModel};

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
        SessionStatus::Retry { attempt, .. } => {
            (format!("重试 {attempt}"), widgets::BadgeVariant::Neutral)
        }
        SessionStatus::Idle => match &model.execution {
            ExecutionState::Failed(_) => ("失败".to_owned(), widgets::BadgeVariant::Neutral),
            ExecutionState::Interrupted(_) => ("已中断".to_owned(), widgets::BadgeVariant::Neutral),
            ExecutionState::Succeeded => ("已完成".to_owned(), widgets::BadgeVariant::Neutral),
            ExecutionState::Running => ("运行中".to_owned(), widgets::BadgeVariant::Accent),
            ExecutionState::Idle => ("空闲".to_owned(), widgets::BadgeVariant::Subtle),
        },
    }
}
