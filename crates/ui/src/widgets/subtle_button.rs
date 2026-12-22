// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use gpui::{App, ClickEvent, Div, ElementId, SharedString, Stateful, Window, div, prelude::*, px};

use theme::{Theme, ui_rem};

/// 轻微文字按钮：高 28px、左右内边距 10px、圆角 8px、次级文字色，
/// 无边框无底色，悬停叠加 `hover_bg`；用于“返回”等次要操作。
pub fn subtle_button(
    theme: &Theme,
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    div()
        .id(id)
        .h(px(28.))
        .px(px(10.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(theme.layout.menu_item_radius)
        .text_color(theme.colors.text_secondary)
        .text_size(ui_rem(12.))
        .cursor_pointer()
        .hover(|style| style.bg(theme.colors.hover_bg))
        .on_click(on_click)
        .child(label.into())
}
