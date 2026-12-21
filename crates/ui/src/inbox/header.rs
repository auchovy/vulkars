// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 收件箱顶部标题栏：标题、待处理计数与全部标记已读按钮。

use gpui::{App, Div, FontWeight, Window, div, prelude::*, px};

use crate::theme::Theme;
use crate::widgets;

use super::{InboxAction, InboxView, click};

pub(crate) fn render<F>(
    theme: &Theme,
    view: &InboxView<'_>,
    on_action: &F,
) -> Div
where
    F: Fn(InboxAction, &mut Window, &mut App) + Clone + 'static,
{
    let mut header = div()
        .flex_shrink_0()
        .h(theme.layout.titlebar_height)
        .px_5()
        .flex()
        .items_center()
        .gap_3()
        .border_b_1()
        .border_color(theme.colors.hairline)
        .bg(theme.colors.titlebar_bg)
        .child(
            div()
                .text_size(px(15.))
                .font_weight(FontWeight::SEMIBOLD)
                .child("收件箱"),
        );
    if view.pending_count > 0 {
        header = header.child(
            div()
                .text_size(px(12.))
                .text_color(theme.colors.text_muted)
                .child(format!("{} 项待处理", view.pending_count)),
        );
    }
    header
        .child(div().flex_1())
        .child(widgets::compact_button(
            theme,
            "inbox-mark-all",
            "全部标记已读",
            false,
            click(on_action, InboxAction::MarkAllSeen),
        ))
        .child(
            div()
                .text_size(px(12.))
                .text_color(theme.colors.text_muted)
                .child(format!("{} 项未读", view.unread_count)),
        )
}
