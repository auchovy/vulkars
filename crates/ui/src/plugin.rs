// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 插件路由占位视图。

use gpui::{Div, div, prelude::*, px};

use crate::theme::Theme;

/// 居中占位的插件视图：标题与说明两行。
pub fn placeholder(theme: &Theme, title: &str, detail: &str) -> Div {
    div()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_1()
        .bg(theme.colors.main_bg)
        .child(
            div()
                .text_size(px(15.))
                .text_color(theme.colors.text_base)
                .child(title.to_owned()),
        )
        .child(
            div()
                .text_size(px(12.))
                .text_color(theme.colors.text_secondary)
                .child(detail.to_owned()),
        )
}
