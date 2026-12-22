// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use gpui::{Div, FontWeight, SharedString, div, prelude::*};

use theme::{Theme, ui_rem};

/// 字段标签：12px medium 次级文字，用于表单分组标题。
pub fn field_label(theme: &Theme, label: impl Into<SharedString>) -> Div {
    div()
        .text_size(ui_rem(12.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme.colors.text_secondary)
        .child(label.into())
}
