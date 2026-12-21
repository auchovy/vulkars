// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 定时任务左侧列表：筛选行、搜索提示、空态与任务行。

use gpui::{
    App, Div, FontWeight, SharedString, Stateful, Window, div, prelude::*, px,
};

use crate::theme::Theme;
use crate::widgets;

use super::screen::{ScheduledAction, click};
use super::Tone;

/// 筛选行的计数项。
pub struct FilterChipView<'a> {
    pub label: &'a str,
    pub count: usize,
    pub selected: bool,
}

/// 任务行的只读数据。
pub struct TaskRowView<'a> {
    pub id: &'a str,
    pub display_name: &'a str,
    pub when: &'a str,
    pub status_label: &'a str,
    pub tone: Tone,
    pub failed: bool,
    pub next_due: Option<&'a str>,
    pub selected: bool,
    pub expanded: bool,
}

/// 列表主体当前要显示的内容。
pub enum ListBody<'a> {
    /// 首次加载且还没有任何任务。
    Loading,
    /// 任务列表为空，引导新建任务。
    Empty,
    /// 有任务但被筛选或搜索词过滤空。
    NoMatches,
    Rows(&'a [TaskRowView<'a>]),
}

/// 左侧列表视图数据。
pub struct ListView<'a> {
    pub query: &'a str,
    pub filters: &'a [FilterChipView<'a>],
    pub body: ListBody<'a>,
}

pub fn render<F>(theme: &Theme, view: &ListView<'_>, on_action: &F) -> Div
where
    F: Fn(ScheduledAction, &mut Window, &mut App) + Clone + 'static,
{
    let mut list = div()
        .w(px(380.))
        .flex_shrink_0()
        .h_full()
        .min_h(px(0.))
        .flex()
        .flex_col()
        .border_r_1()
        .border_color(theme.colors.hairline);

    list = list.child(
        div()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap_2()
            .p_4()
            .border_b_1()
            .border_color(theme.colors.hairline)
            .child(filter_row(theme, view.filters, on_action))
            .child(search_box(theme, view.query)),
    );

    match &view.body {
        ListBody::Loading => list.child(div().p_6().child(
            widgets::empty_state_with_icon(
                theme,
                "↻",
                "正在加载定时任务…",
                "连接服务端后显示全部任务。",
            ),
        )),
        ListBody::Empty => list.child(
            div()
                .p_6()
                .flex()
                .flex_col()
                .gap_3()
                .child(widgets::empty_state_with_icon(
                    theme,
                    "↻",
                    "还没有定时任务",
                    "新建任务，指定它做什么、什么时候跑、在哪个项目里跑。",
                ))
                .child(new_task_button(theme, on_action)),
        ),
        ListBody::NoMatches => list.child(div().p_6().child(
            widgets::empty_state_with_icon(
                theme,
                "↻",
                "没有符合当前筛选的任务",
                "换个筛选或搜索词，查看其他任务。",
            ),
        )),
        ListBody::Rows(rows) => {
            let cards: Vec<Stateful<Div>> = rows
                .iter()
                .enumerate()
                .map(|(index, task)| task_row(theme, task, index, on_action))
                .collect();
            list.child(
                div()
                    .id("scheduled-list-scroll")
                    .flex_1()
                    .min_h(px(0.))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .p_3()
                    .children(cards),
            )
        }
    }
}

fn filter_row<F>(theme: &Theme, filters: &[FilterChipView<'_>], on_action: &F) -> Div
where
    F: Fn(ScheduledAction, &mut Window, &mut App) + Clone + 'static,
{
    let chips = filters.iter().enumerate().map(|(index, filter)| {
        let selected = filter.selected;
        div()
            .id(format!("scheduled-filter-{}", filter.label))
            .h(px(24.))
            .px_2()
            .flex()
            .items_center()
            .gap_1()
            .rounded_md()
            .text_size(px(12.))
            .cursor_pointer()
            .when(selected, |el| {
                el.bg(theme.colors.active_bg)
                    .text_color(theme.colors.text_base)
            })
            .when(!selected, |el| {
                el.text_color(theme.colors.text_secondary)
                    .hover(|style| style.bg(theme.colors.hover_bg))
            })
            .on_click(click(on_action, ScheduledAction::SelectFilter(index)))
            .child(SharedString::from(filter.label))
            .child(
                div()
                    .text_size(px(11.))
                    .text_color(theme.colors.text_muted)
                    .child(format!("{}", filter.count)),
            )
    });
    div().flex().items_center().gap_1().children(chips)
}

fn search_box(theme: &Theme, query: &str) -> Div {
    let text = if query.is_empty() {
        SharedString::from("搜索定时任务")
    } else {
        SharedString::from(format!("搜索：{query}"))
    };
    div()
        .flex()
        .items_center()
        .gap_2()
        .h(px(30.))
        .px_3()
        .rounded_md()
        .bg(theme.colors.raised_bg)
        .border_1()
        .border_color(theme.colors.hairline)
        .text_size(px(12.))
        .text_color(theme.colors.text_muted)
        .child(text)
}

fn new_task_button<F>(theme: &Theme, on_action: &F) -> Stateful<Div>
where
    F: Fn(ScheduledAction, &mut Window, &mut App) + Clone + 'static,
{
    widgets::compact_button(
        theme,
        "scheduled-new-empty",
        "新建定时任务",
        true,
        click(on_action, ScheduledAction::OpenNewTask),
    )
}

fn task_row<F>(
    theme: &Theme,
    task: &TaskRowView<'_>,
    index: usize,
    on_action: &F,
) -> Stateful<Div>
where
    F: Fn(ScheduledAction, &mut Window, &mut App) + Clone + 'static,
{
    let active = task.selected || task.expanded;
    let tone = match task.tone {
        Tone::Critical => Some(theme.colors.accent),
        Tone::Success => Some(theme.colors.success),
        Tone::Neutral => None,
    };
    let mut meta = div()
        .flex()
        .items_center()
        .gap_2()
        .child(
            div()
                .text_size(px(11.))
                .text_color(theme.colors.text_muted)
                .child(SharedString::from(task.when)),
        )
        .child(
            div()
                .text_size(px(11.))
                .text_color(tone.unwrap_or(theme.colors.text_secondary))
                .child(SharedString::from(task.status_label)),
        );
    if task.failed {
        meta = meta.child(
            div()
                .text_size(px(11.))
                .text_color(theme.colors.accent)
                .child("失败"),
        );
    }
    if let Some(due) = task.next_due {
        meta = meta.child(
            div()
                .text_size(px(11.))
                .text_color(theme.colors.text_muted)
                .child(SharedString::from(due)),
        );
    }

    div()
        .id(format!("scheduled-task-{}", task.id))
        .flex()
        .flex_col()
        .gap_1()
        .p_3()
        .rounded_lg()
        .border_1()
        .border_color(if active {
            theme.colors.accent
        } else {
            theme.colors.hairline
        })
        .when(active, |el| el.bg(theme.colors.active_bg))
        .when(!active, |el| el.bg(theme.colors.raised_bg))
        .cursor_pointer()
        .hover(|style| style.bg(theme.colors.hover_bg))
        .on_click(click(on_action, ScheduledAction::SelectTask(index)))
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .size(px(26.))
                        .flex_shrink_0()
                        .rounded_md()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(theme.colors.hover_bg)
                        .text_size(px(12.))
                        .text_color(tone.unwrap_or(theme.colors.text_secondary))
                        .child("↻"),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .truncate()
                        .text_size(px(13.))
                        .font_weight(FontWeight::MEDIUM)
                        .child(SharedString::from(task.display_name)),
                ),
        )
        .child(meta)
}
