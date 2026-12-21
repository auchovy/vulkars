// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 执行日志分组内容：空态、加载、失败提示与运行记录列表。

use gpui::{Div, SharedString, div, prelude::*, px};

use crate::theme::Theme;

/// 一条执行日志的只读数据。
pub struct LogEntryView<'a> {
    pub at: &'a str,
    pub text: &'a str,
}

/// 执行日志视图状态。
pub enum LogsView<'a> {
    Idle,
    Loading,
    Failed,
    Ready(&'a [LogEntryView<'a>]),
}

/// 渲染执行日志内容；分组标题由调用方的 `group_section` 提供。
pub fn render(theme: &Theme, view: &LogsView<'_>) -> Div {
    match view {
        LogsView::Idle => muted_text(theme, SharedString::from("还没有执行记录。")),
        LogsView::Loading => muted_text(theme, SharedString::from("正在加载执行日志…")),
        LogsView::Failed => div()
            .text_size(px(12.))
            .text_color(theme.colors.accent)
            .child("无法加载执行日志。"),
        LogsView::Ready(entries) if entries.is_empty() => {
            muted_text(theme, SharedString::from("还没有执行记录。"))
        }
        LogsView::Ready(entries) => {
            let rows = entries.iter().map(|entry| {
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .p_3()
                    .rounded_md()
                    .bg(theme.colors.raised_bg)
                    .border_1()
                    .border_color(theme.colors.hairline)
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(theme.colors.text_muted)
                            .child(SharedString::from(entry.at)),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .line_height(px(20.))
                            .text_color(theme.colors.text_base)
                            .child(SharedString::from(entry.text)),
                    )
            });
            div().flex().flex_col().gap_2().children(rows)
        }
    }
}

fn muted_text(theme: &Theme, text: SharedString) -> Div {
    div()
        .text_size(px(12.))
        .text_color(theme.colors.text_muted)
        .child(text)
}
