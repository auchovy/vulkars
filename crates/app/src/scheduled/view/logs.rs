// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 执行日志分组内容：空态、加载、失败提示与运行记录列表。

use gpui::{AnyElement, Div, prelude::*};

use crate::module;
use crate::module::Tone;
use theme::Theme;

/// 一条执行日志的只读数据。
pub struct LogEntryView<'a> {
    pub at: &'a str,
    pub text: &'a str,
}

/// 执行日志视图状态。
#[derive(Clone, Copy)]
pub enum LogsView<'a> {
    Idle,
    Loading,
    Failed,
    Ready(&'a [LogEntryView<'a>]),
}

/// 渲染执行日志内容；小节标题由调用方的 `module::section` 提供。
pub(crate) fn render(theme: &Theme, view: &LogsView<'_>) -> Div {
    match view {
        LogsView::Idle => module::status_box(theme, "还没有执行记录。", Tone::Neutral),
        LogsView::Loading => module::status_box(theme, "正在加载执行日志…", Tone::Neutral),
        LogsView::Failed => module::status_box(theme, "无法加载执行日志。", Tone::Danger),
        LogsView::Ready(entries) if entries.is_empty() => {
            module::status_box(theme, "还没有执行记录。", Tone::Neutral)
        }
        LogsView::Ready(entries) => {
            let rows: Vec<AnyElement> = entries
                .iter()
                .map(|entry| module::timeline_item(theme, entry.at, entry.text).into_any_element())
                .collect();
            module::list_stack(rows)
        }
    }
}
