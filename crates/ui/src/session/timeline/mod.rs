// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 会话时间线视觉组件：消息气泡、工具卡片、工作步骤与流式光标。
//!
//! 视图只借用调用方模型里的文本；展开状态与工具详情由调用方投影到
//! [`TimelineView`]。点击动作通过回调交回调用方。

mod message;
mod tool;
mod working;

use gpui::{AnyElement, App, Window, div, prelude::*, px};

use crate::selection::SelectionHandle;
use crate::theme::Theme;
use crate::widgets;

pub use message::{
    AssistantMessageView, FileChipView, MessageView, PartView, ReasoningView, TextBlockView,
    UserMessageView,
};
pub use tool::{ToolDetailView, ToolStatusKind, ToolView};
pub use working::{RetryView, WorkingStepView};

/// 时间线整体视图。
pub struct TimelineView<'a> {
    pub messages: Vec<MessageView<'a>>,
    pub working_step: Option<WorkingStepView<'a>>,
    pub retry: Option<RetryView<'a>>,
    /// 执行失败时的错误信息。
    pub failure: Option<&'a str>,
}

/// 时间线点击动作。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TimelineAction {
    /// 展开或折叠指定 id 的工具卡片。
    ToggleTool(String),
}

/// 渲染完整时间线（不含外层滚动容器）。
pub fn render<F>(
    theme: &Theme,
    view: &TimelineView<'_>,
    selection: &SelectionHandle,
    on_action: F,
) -> AnyElement
where
    F: Fn(TimelineAction, &mut Window, &mut App) + Clone + 'static,
{
    let messages = view
        .messages
        .iter()
        .map(|message| message::render(theme, message, selection, &on_action))
        .collect::<Vec<_>>();

    let mut column = div().flex().flex_col().gap(px(16.)).w_full();
    if messages.is_empty() {
        column = column.child(widgets::empty_state(
            theme,
            "还没有消息",
            "发送一条消息开始新的对话。",
        ));
    } else {
        column = column.children(messages);
    }
    if let Some(step) = &view.working_step {
        column = column.child(working::working_step_row(theme, step));
    }
    if let Some(retry) = &view.retry {
        column = column.child(working::retry_row(theme, retry));
    }
    if let Some(error) = view.failure {
        column = column.child(
            div()
                .text_size(px(12.))
                .line_height(px(18.))
                .text_color(theme.colors.danger)
                .child(format!("执行失败：{error}")),
        );
    }
    column.into_any_element()
}
