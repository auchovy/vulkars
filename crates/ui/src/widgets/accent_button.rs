// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use gpui::{
    App, ClickEvent, Div, ElementId, FontWeight, SharedString, Stateful, Window, div, prelude::*,
    px,
};

use theme::{Theme, ui_rem};

/// 强调主按钮：高 30px、左右内边距 12px、强调色底与反色文字、字重 medium，
/// 悬停降到 0.9 透明度；用于连接对话框等引导流程的主操作。
pub fn accent_button(
    theme: &Theme,
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    div()
        .id(id)
        .h(px(30.))
        .px(px(12.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(theme.layout.menu_item_radius)
        .bg(theme.colors.accent)
        .text_color(theme.colors.main_bg)
        .text_size(ui_rem(12.))
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .hover(|style| style.opacity(0.9))
        .on_click(on_click)
        .child(label.into())
}
