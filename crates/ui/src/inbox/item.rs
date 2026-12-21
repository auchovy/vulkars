// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 收件箱事项行视觉组件。

use gpui::{
    App, Div, FontWeight, Rgba, SharedString, Stateful, Window, div, prelude::*, px,
};

use crate::theme::Theme;

use super::time::relative_time;
use super::{InboxAction, click};

/// 条目状态，决定列表行的强调色与详情面板的已决定状态。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InboxItemStatus {
    Pending,
    Done,
    Failed,
}

impl InboxItemStatus {
    pub(crate) fn tone(self, theme: &Theme) -> Rgba {
        match self {
            Self::Done => theme.colors.success,
            Self::Failed => theme.colors.accent,
            Self::Pending => theme.colors.text_secondary,
        }
    }

    pub(crate) fn is_decided(self) -> bool {
        self != Self::Pending
    }
}

/// 条目种类，决定详情面板的可执行动作行。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InboxItemKind {
    Question,
    Approval,
    Failure,
    Output,
    Result,
}

/// 列表事项行的只读数据。
pub struct InboxItemView<'a> {
    /// 事项稳定键，用于行元素 id。
    pub key: &'a str,
    pub kind_label: &'a str,
    pub title: &'a str,
    pub summary: &'a str,
    pub source_label: &'a str,
    pub created_at: i64,
    pub status: InboxItemStatus,
    pub status_label: &'a str,
    pub selected: bool,
    pub unread: bool,
}

pub(crate) fn render<F>(
    theme: &Theme,
    item: &InboxItemView<'_>,
    index: usize,
    now: i64,
    on_action: &F,
) -> Stateful<Div>
where
    F: Fn(InboxAction, &mut Window, &mut App) + Clone + 'static,
{
    let tone = item.status.tone(theme);
    div()
        .id(format!("inbox-item-{}", item.key))
        .flex()
        .flex_col()
        .gap_1()
        .p_3()
        .rounded_lg()
        .border_1()
        .border_color(if item.selected {
            theme.colors.accent
        } else {
            theme.colors.hairline
        })
        .when(item.selected, |el| el.bg(theme.colors.active_bg))
        .when(!item.selected, |el| el.bg(theme.colors.raised_bg))
        .cursor_pointer()
        .hover(|style| style.bg(theme.colors.hover_bg))
        .on_click(click(on_action, InboxAction::SelectItem(index)))
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .flex_shrink_0()
                        .text_size(px(11.))
                        .text_color(tone)
                        .child(SharedString::from(item.kind_label)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .truncate()
                        .text_size(px(13.))
                        .font_weight(FontWeight::MEDIUM)
                        .child(SharedString::from(item.title)),
                )
                .when(item.unread, |el| {
                    el.child(
                        div()
                            .size(px(6.))
                            .rounded_full()
                            .bg(theme.colors.accent),
                    )
                }),
        )
        .child(
            div()
                .text_size(px(12.))
                .text_color(theme.colors.text_secondary)
                .child(SharedString::from(item.summary)),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .truncate()
                        .text_size(px(11.))
                        .text_color(theme.colors.text_muted)
                        .child(SharedString::from(item.source_label)),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .text_size(px(11.))
                        .text_color(theme.colors.text_muted)
                        .child(relative_time(item.created_at, now)),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .text_size(px(11.))
                        .text_color(tone)
                        .child(SharedString::from(item.status_label)),
                ),
        )
}
