// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use gpui::{Div, SharedString, div, prelude::*, px};

use theme::{Theme, ui_rem};

/// 步骤标记：22px 圆形序号 + 步骤文案；当前步骤用发送键底色与主文字色。
pub fn step_chip(theme: &Theme, index: u32, label: impl Into<SharedString>, current: bool) -> Div {
    div()
        .flex()
        .items_center()
        .gap_2()
        .child(
            div()
                .size(px(22.))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(if current {
                    theme.colors.send_bg
                } else {
                    theme.colors.raised_bg
                })
                .text_size(ui_rem(11.))
                .text_color(if current {
                    theme.colors.text_base
                } else {
                    theme.colors.text_muted
                })
                .child(index.to_string()),
        )
        .child(
            div()
                .text_size(ui_rem(12.))
                .text_color(if current {
                    theme.colors.text_base
                } else {
                    theme.colors.text_muted
                })
                .child(label.into()),
        )
}
