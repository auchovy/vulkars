// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use gpui::{
    App, ClickEvent, CursorStyle, Div, ElementId, FontWeight, SharedString, Stateful, Window, div,
    prelude::*,
};

use theme::{Theme, ui_rem};

/// 列表行：高度 / 圆角 / 左右内边距取 Layout::menu_item_*（30px / 8px / 8px），
/// 来源 menu.css 菜单项规则；悬停底色 menu_item_hover，选中底色 raised_bg，
/// 文字取 text_main（--v2-replica-text-main）。
pub fn list_row(
    theme: &Theme,
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    selected: bool,
    disabled: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let label: SharedString = label.into();
    let row = div()
        .id(id)
        .h(theme.layout.menu_item_height)
        .px(theme.layout.menu_item_padding)
        .flex()
        .items_center()
        .rounded(theme.layout.menu_item_radius)
        .text_size(ui_rem(13.))
        .line_height(ui_rem(20.))
        .font_weight(FontWeight::NORMAL)
        .text_color(if selected {
            theme.colors.text_base
        } else {
            theme.colors.text_main
        })
        .child(label);

    let row = if selected {
        row.bg(theme.colors.raised_bg)
    } else {
        row.hover(|style| style.bg(theme.colors.menu_item_hover))
    };

    if disabled {
        row.opacity(0.45).cursor(CursorStyle::OperationNotAllowed)
    } else {
        row.on_click(on_click)
    }
}
