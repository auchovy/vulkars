// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use gpui::{Div, FontWeight, SharedString, div, prelude::*, px};

use theme::{Theme, ui_rem};

/// 空状态占位：纵向居中，间距 8px、内边距 24px；
/// 标题 14px / 20px medium（--font-size-base / --line-height-compact），
/// 描述 13px / 20px（checkbox description 字号，--line-height-compact），
/// 描述文字取 text_secondary（--v2-text-text-muted）。
pub fn empty_state(
    theme: &Theme,
    title: impl Into<SharedString>,
    description: impl Into<SharedString>,
) -> Div {
    let title: SharedString = title.into();
    let description: SharedString = description.into();

    div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(8.))
        .p(px(24.))
        .child(
            div()
                .text_size(ui_rem(14.))
                .line_height(ui_rem(20.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.colors.text_base)
                .child(title),
        )
        .child(
            div()
                .text_size(ui_rem(13.))
                .line_height(ui_rem(20.))
                .font_weight(FontWeight::NORMAL)
                .text_color(theme.colors.text_secondary)
                .child(description),
        )
}
