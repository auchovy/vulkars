// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use gpui::{Div, div, prelude::*, px};

use theme::{Theme, ui_rem};

pub fn tab_chip(theme: &Theme, label: &'static str, selected: bool) -> Div {
    div()
        .h(px(26.))
        .px_2()
        .flex()
        .items_center()
        .rounded(px(8.))
        .text_size(ui_rem(12.))
        .when(selected, |el| {
            el.bg(theme.colors.raised_bg)
                .text_color(theme.colors.text_base)
        })
        .when(!selected, |el| {
            el.text_color(theme.colors.text_secondary)
                .hover(|style| style.bg(theme.colors.hover_bg))
        })
        .child(label)
}
