// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use gpui::{Div, FontWeight, div, prelude::*};

use theme::{Theme, ui_rem};

pub fn section_label(theme: &Theme, label: &'static str) -> Div {
    div()
        .h(theme.layout.section_height)
        .px_2()
        .flex()
        .items_center()
        .text_size(ui_rem(12.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme.colors.text_secondary)
        .child(label)
}
