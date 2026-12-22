// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use gpui::{Div, SharedString, div, prelude::*, px};

use theme::{Theme, ui_rem};

/// 只读输入框外壳：高 32px、左右内边距 12px、圆角 8px、
/// 抬升底色与发丝描边、13px 正文字号。
pub fn input_box(theme: &Theme, value: impl Into<SharedString>) -> Div {
    div()
        .h(px(32.))
        .px_3()
        .flex()
        .items_center()
        .rounded_md()
        .bg(theme.colors.raised_bg)
        .border_1()
        .border_color(theme.colors.hairline)
        .text_size(ui_rem(13.))
        .text_color(theme.colors.text_base)
        .child(value.into())
}
