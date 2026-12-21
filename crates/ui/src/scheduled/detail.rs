// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 定时任务详情：标题、统计、最近记录、提示词、执行日志、最近输出与操作按钮。

use gpui::{
    App, Div, FontWeight, SharedString, Window, div, prelude::*, px,
};

use crate::theme::Theme;
use crate::widgets;

use super::logs::{self, LogsView};
use super::screen::{ScheduledAction, click};
use super::Tone;

/// 详情页状态操作：已完成的任务不提供该操作。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatusAction {
    Pause,
    Resume,
}

/// 任务详情视图数据。
pub struct DetailView<'a> {
    pub display_name: &'a str,
    pub when: &'a str,
    pub status_label: &'a str,
    pub tz: &'a str,
    pub next_run: &'a str,
    pub project: &'a str,
    pub run_count: u32,
    pub last_outcome: &'a str,
    pub tone: Tone,
    pub last_fired: &'a str,
    pub fired: bool,
    pub output_preview: Option<&'a str>,
    pub prompt: &'a str,
    pub logs: LogsView<'a>,
    pub last_output: Option<&'a str>,
    pub status_action: Option<StatusAction>,
}

/// 渲染详情区域；没有选中任务时显示占位空态。
pub fn render<F>(theme: &Theme, view: Option<&DetailView<'_>>, on_action: &F) -> Div
where
    F: Fn(ScheduledAction, &mut Window, &mut App) + Clone + 'static,
{
    let pane = div()
        .flex_1()
        .min_w(px(0.))
        .min_h(px(0.))
        .h_full()
        .flex()
        .flex_col();

    let Some(view) = view else {
        return pane.child(
            div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .child(widgets::empty_state_with_icon(
                    theme,
                    "↻",
                    "选择一个定时任务",
                    "选择任务以查看它的计划和最近结果。",
                )),
        );
    };

    let mut body = div()
        .id("scheduled-detail-scroll")
        .flex_1()
        .min_h(px(0.))
        .overflow_y_scroll()
        .p_6()
        .flex()
        .flex_col()
        .gap_5();

    body = body.child(
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .text_size(px(18.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(SharedString::from(view.display_name)),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(theme.colors.text_muted)
                    .child(format!(
                        "{} · {} · 时区 {}",
                        view.when, view.status_label, view.tz
                    )),
            ),
    );

    body = body.child(
        div()
            .flex()
            .flex_wrap()
            .gap_2()
            .children(vec![
                widgets::stat(theme, "下次运行", SharedString::from(view.next_run)),
                widgets::stat(theme, "工作目录", SharedString::from(view.project)),
                widgets::stat(
                    theme,
                    "运行次数",
                    SharedString::from(view.run_count.to_string()),
                ),
                widgets::stat(theme, "最近结果", SharedString::from(view.last_outcome)),
            ]),
    );

    body = body.child(widgets::group_section(
        theme,
        "最近记录",
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(
                div()
                    .size(px(8.))
                    .rounded_full()
                    .bg(match view.tone {
                        Tone::Critical => theme.colors.accent,
                        Tone::Success => theme.colors.success,
                        Tone::Neutral => theme.colors.text_muted,
                    }),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .text_size(px(12.))
                    .text_color(theme.colors.text_muted)
                    .child(SharedString::from(view.last_fired)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .truncate()
                    .text_size(px(13.))
                    .text_color(theme.colors.text_base)
                    .child(record_text(view)),
            ),
    ));

    body = body.child(widgets::group_section(
        theme,
        "提示词",
        div()
            .p_3()
            .rounded_md()
            .bg(theme.colors.raised_bg)
            .border_1()
            .border_color(theme.colors.hairline)
            .text_size(px(13.))
            .line_height(px(22.))
            .text_color(theme.colors.text_base)
            .child(SharedString::from(view.prompt)),
    ));

    body = body.child(widgets::group_section(
        theme,
        "执行日志",
        logs::render(theme, &view.logs),
    ));

    if let Some(output) = view.last_output {
        body = body.child(widgets::group_section(
            theme,
            "最近输出",
            div()
                .p_3()
                .rounded_md()
                .bg(theme.colors.raised_bg)
                .border_1()
                .border_color(theme.colors.hairline)
                .text_size(px(12.))
                .line_height(px(20.))
                .text_color(theme.colors.text_secondary)
                .child(SharedString::from(output)),
        ));
    }

    let mut actions = div().flex().items_center().gap_2();
    if let Some(status_action) = view.status_action {
        let (id, label) = match status_action {
            StatusAction::Resume => ("scheduled-resume", "恢复"),
            StatusAction::Pause => ("scheduled-pause", "暂停"),
        };
        actions = actions.child(widgets::compact_button(
            theme,
            id,
            label,
            false,
            click(on_action, ScheduledAction::ToggleTaskStatus),
        ));
    }
    actions = actions.child(widgets::compact_button(
        theme,
        "scheduled-delete",
        "删除",
        false,
        click(on_action, ScheduledAction::DeleteTask),
    ));
    body = body.child(actions);

    pane.child(body)
}

fn record_text(view: &DetailView<'_>) -> SharedString {
    if let Some(line) = view.output_preview {
        return SharedString::from(line);
    }
    if view.fired {
        return SharedString::from(view.last_outcome);
    }
    SharedString::from("还没有运行记录。")
}
