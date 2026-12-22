// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use gpui::{Div, SharedString, div, prelude::*, px};

use theme::{Theme, ui_rem};

/// 统计卡片：固定 180px 宽、内边距 12px、圆角 8px、抬升底色与发丝描边，
/// 上方 11px 弱化标签，下方 13px 数值。
pub fn stat(theme: &Theme, label: impl Into<SharedString>, value: impl Into<SharedString>) -> Div {
    div()
        .w(px(180.))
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
                .text_size(ui_rem(11.))
                .text_color(theme.colors.text_muted)
                .child(label.into()),
        )
        .child(
            div()
                .text_size(ui_rem(13.))
                .text_color(theme.colors.text_base)
                .child(value.into()),
        )
}
