// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 会话页“队列”面板：展示尚未投递的条目，并提供切换投递方式与取消操作。

use gpui::{App, AnyElement, ClickEvent, Div, Window, div, prelude::*, px};

use theme::{Theme, ui_rem};
use ui::widgets::{BadgeVariant, badge, subtle_button};

/// 队列面板的一行投影。
pub struct QueueRowView<'a> {
    pub id: &'a str,
    pub kind: &'a str,
    pub text: String,
    pub delivery: &'a str,
    /// 投递切换按钮的文案；`None` 表示该条目不允许切换投递方式。
    pub toggle_label: Option<&'static str>,
}

/// 队列行操作。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QueueAction {
    ToggleDelivery(String),
    Cancel(String),
}

/// 渲染队列面板；没有条目时返回 `None`。
pub fn render(
    theme: &Theme,
    rows: &[QueueRowView<'_>],
    on_action: impl Fn(QueueAction, &mut Window, &mut App) + Clone + 'static,
) -> Option<AnyElement> {
    if rows.is_empty() {
        return None;
    }
    let mut panel = div()
        .w_full()
        .max_w(theme.layout.conversation_max_width)
        .flex()
        .flex_col()
        .rounded(theme.layout.menu_radius)
        .border_1()
        .border_color(theme.colors.hairline)
        .bg(theme.colors.raised_bg)
        .overflow_hidden();
    panel = panel.child(
        div()
            .flex()
            .items_center()
            .justify_between()
            .px(px(12.))
            .pt(px(8.))
            .pb(px(4.))
            .child(
                div()
                    .text_size(ui_rem(12.))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(theme.colors.text_secondary)
                    .child(format!("队列 · {} 项", rows.len())),
            ),
    );
    for row in rows {
        panel = panel.child(render_row(theme, row, on_action.clone()));
    }
    Some(
        div()
            .flex_shrink_0()
            .flex()
            .justify_center()
            .px(px(24.))
            .pb(px(8.))
            .child(panel)
            .into_any_element(),
    )
}

fn render_row(
    theme: &Theme,
    row: &QueueRowView<'_>,
    on_action: impl Fn(QueueAction, &mut Window, &mut App) + Clone + 'static,
) -> Div {
    let mut actions = div().flex().items_center().gap(px(4.));
    if let Some(label) = row.toggle_label {
        let id = row.id.to_owned();
        let toggle = on_action.clone();
        actions = actions.child(subtle_button(
            theme,
            format!("queue-toggle-{}", row.id),
            label,
            move |_: &ClickEvent, window, cx| {
                toggle(QueueAction::ToggleDelivery(id.clone()), window, cx);
            },
        ));
    }
    let id = row.id.to_owned();
    let cancel = on_action;
    actions = actions.child(subtle_button(
        theme,
        format!("queue-cancel-{}", row.id),
        "取消",
        move |_: &ClickEvent, window, cx| {
            cancel(QueueAction::Cancel(id.clone()), window, cx);
        },
    ));
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .px(px(12.))
        .py(px(4.))
        .border_t_1()
        .border_color(theme.colors.hairline)
        .child(badge(theme, row.kind, BadgeVariant::Subtle))
        .child(badge(theme, row.delivery, BadgeVariant::Neutral))
        .child(
            div()
                .min_w(px(0.))
                .flex_1()
                .truncate()
                .text_size(ui_rem(13.))
                .text_color(theme.colors.text_base)
                .child(row.text.clone()),
        )
        .child(actions)
}
