// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 输入区通用 chip 容器与移除按钮，供附件条与引用条共用。

use gpui::{App, ClickEvent, Div, Stateful, Window, div, prelude::*, px};

use theme::{Theme, ui_rem};

/// chip 条容器：横向排列并自动换行。
pub(super) fn strip(id: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .w_full()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_2()
}

/// 单个 chip 的外壳：固定高度、圆角与边框。
pub(super) fn surface(theme: &Theme, id: String) -> Stateful<Div> {
    div()
        .id(id)
        .h(px(30.))
        .pl(px(4.))
        .pr(px(4.))
        .flex()
        .items_center()
        .gap_2()
        .rounded_lg()
        .border_1()
        .border_color(theme.colors.hairline)
        .bg(theme.colors.active_bg)
}

/// chip 右侧的移除按钮。
pub(super) fn remove_button(
    theme: &Theme,
    id: String,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    div()
        .id(id)
        .size(px(20.))
        .flex_shrink_0()
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .text_size(ui_rem(12.))
        .line_height(ui_rem(16.))
        .text_color(theme.colors.text_muted)
        .cursor_pointer()
        .hover(|style| {
            style
                .bg(theme.colors.hover_bg)
                .text_color(theme.colors.text_base)
        })
        .on_click(on_click)
        .child("×")
}
