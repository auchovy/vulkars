// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 收件箱详情面板：事项头部、事实行、处理记录卡片与动作行。

use gpui::{
    App, Div, FontWeight, SharedString, Window, div, prelude::*, px,
};

use crate::theme::Theme;
use crate::widgets;

use super::item::{InboxItemKind, InboxItemStatus};
use super::time::{format_time, relative_time};
use super::{InboxAction, InboxDecisionKind, click};

/// 一条标签与值的事实行数据。
pub struct InboxFactView<'a> {
    pub label: &'a str,
    pub value: &'a str,
}

/// 处理记录卡片数据。
pub struct InboxResolutionView<'a> {
    pub decision_label: &'a str,
    pub at: i64,
    pub answers: &'a [InboxFactView<'a>],
}

/// 选中事项的详情数据。
pub struct InboxDetailItemView<'a> {
    pub kind: InboxItemKind,
    pub kind_label: &'a str,
    pub status: InboxItemStatus,
    pub status_label: &'a str,
    pub title: &'a str,
    pub summary: &'a str,
    pub source_label: &'a str,
    pub created_at: i64,
    pub resolution: Option<InboxResolutionView<'a>>,
    pub can_delete_history: bool,
}

/// 详情面板视图数据；`item` 为 `None` 时展示未选中空态。
pub struct InboxDetailView<'a> {
    pub item: Option<InboxDetailItemView<'a>>,
}

pub(crate) fn render<F>(
    theme: &Theme,
    view: &InboxDetailView<'_>,
    now: i64,
    on_action: &F,
) -> Div
where
    F: Fn(InboxAction, &mut Window, &mut App) + Clone + 'static,
{
    let pane = div()
        .flex_1()
        .min_w(px(0.))
        .min_h(px(0.))
        .h_full()
        .flex()
        .flex_col();

    let Some(item) = &view.item else {
        return pane.child(
            div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .child(widgets::empty_state_with_icon(
                    theme,
                    "✉",
                    "选择一项",
                    "从左侧列表选择一项，这里显示它的事实与可执行的操作。",
                )),
        );
    };

    let mut body = div()
        .id("inbox-detail-scroll")
        .flex_1()
        .min_h(px(0.))
        .overflow_y_scroll()
        .p_6()
        .flex()
        .flex_col()
        .gap_4()
        .child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .text_size(px(11.))
                                .text_color(theme.colors.text_muted)
                                .child(SharedString::from(item.kind_label)),
                        )
                        .child(
                            div()
                                .text_size(px(11.))
                                .text_color(theme.colors.text_muted)
                                .child(SharedString::from(item.status_label)),
                        ),
                )
                .child(
                    div()
                        .text_size(px(18.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(SharedString::from(item.title)),
                )
                .child(
                    div()
                        .text_size(px(13.))
                        .line_height(px(22.))
                        .text_color(theme.colors.text_secondary)
                        .child(SharedString::from(item.summary)),
                ),
        );

    body = body.child(
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(fact_row(theme, "来源", item.source_label))
            .child(fact_row(
                theme,
                "收到时间",
                &format_time(item.created_at),
            )),
    );

    if let Some(resolution) = &item.resolution {
        let mut card = div()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .rounded_md()
            .bg(theme.colors.raised_bg)
            .border_1()
            .border_color(theme.colors.hairline)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(theme.colors.text_base)
                            .child(SharedString::from(resolution.decision_label)),
                    )
                    .child(div().flex_1())
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(theme.colors.text_muted)
                            .child(relative_time(resolution.at, now)),
                    ),
            );
        for answer in resolution.answers {
            card = card.child(fact_row(theme, answer.label, answer.value));
        }
        body = body.child(card);
    } else if item.status == InboxItemStatus::Done {
        body = body.child(
            div()
                .text_size(px(12.))
                .text_color(theme.colors.text_muted)
                .child("已处理"),
        );
    }

    if !item.status.is_decided() {
        body = body.child(action_row(theme, item.kind, on_action));
    }

    if item.can_delete_history {
        body = body.child(
            div()
                .flex()
                .items_center()
                .child(widgets::compact_button(
                    theme,
                    "inbox-delete",
                    "从历史中删除",
                    false,
                    click(on_action, InboxAction::DeleteSelected),
                )),
        );
    }

    pane.child(body)
}

fn fact_row(theme: &Theme, label: &str, value: &str) -> Div {
    div()
        .flex()
        .gap_2()
        .child(
            div()
                .w(px(96.))
                .flex_shrink_0()
                .text_size(px(13.))
                .text_color(theme.colors.text_muted)
                .child(SharedString::from(label)),
        )
        .child(
            div()
                .min_w(px(0.))
                .truncate()
                .text_size(px(13.))
                .text_color(theme.colors.text_base)
                .child(SharedString::from(value)),
        )
}

fn action_row<F>(
    theme: &Theme,
    kind: InboxItemKind,
    on_action: &F,
) -> Div
where
    F: Fn(InboxAction, &mut Window, &mut App) + Clone + 'static,
{
    let mut row = div().flex().flex_wrap().items_center().gap_2();
    match kind {
        InboxItemKind::Approval => {
            row = row
                .child(widgets::compact_button(
                    theme,
                    "inbox-open",
                    "打开",
                    false,
                    click(on_action, InboxAction::OpenSelected),
                ))
                .child(widgets::compact_button(
                    theme,
                    "inbox-reject",
                    "拒绝",
                    false,
                    click(
                        on_action,
                        InboxAction::ResolveSelected(InboxDecisionKind::Reject),
                    ),
                ))
                .child(widgets::compact_button(
                    theme,
                    "inbox-always",
                    "始终允许",
                    false,
                    click(
                        on_action,
                        InboxAction::ResolveSelected(InboxDecisionKind::Always),
                    ),
                ))
                .child(widgets::compact_button(
                    theme,
                    "inbox-approve",
                    "批准本次",
                    true,
                    click(
                        on_action,
                        InboxAction::ResolveSelected(InboxDecisionKind::Once),
                    ),
                ));
        }
        InboxItemKind::Question => {
            row = row
                .child(widgets::compact_button(
                    theme,
                    "inbox-later",
                    "稍后处理",
                    false,
                    click(on_action, InboxAction::MarkSelectedSeen),
                ))
                .child(widgets::compact_button(
                    theme,
                    "inbox-open",
                    "打开",
                    false,
                    click(on_action, InboxAction::OpenSelected),
                ));
        }
        InboxItemKind::Failure | InboxItemKind::Output => {
            row = row
                .child(widgets::compact_button(
                    theme,
                    "inbox-dismiss",
                    "忽略",
                    false,
                    click(
                        on_action,
                        InboxAction::ResolveSelected(InboxDecisionKind::Dismissed),
                    ),
                ))
                .child(widgets::compact_button(
                    theme,
                    "inbox-open",
                    "打开",
                    true,
                    click(on_action, InboxAction::OpenSelected),
                ));
        }
        InboxItemKind::Result => {
            row = row
                .child(widgets::compact_button(
                    theme,
                    "inbox-mark-read",
                    "标记已读",
                    false,
                    click(on_action, InboxAction::MarkSelectedSeen),
                ))
                .child(widgets::compact_button(
                    theme,
                    "inbox-open",
                    "打开",
                    true,
                    click(on_action, InboxAction::OpenSelected),
                ));
        }
    }
    row
}
