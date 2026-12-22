// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use gpui::{
    App, ClickEvent, CursorStyle, Div, ElementId, FontWeight, SharedString, Stateful, Window, div,
    prelude::*, px,
};

use theme::{Theme, ui_rem};

use crate::icons::Icon;

/// 复选框：控件 18×18、圆角 6px，未选中用控件灰底填充、无描边；
/// 选中底色 `system_accent`（悬停 `system_accent_hover`），勾选标记用矢量对勾。
/// 标签 14px、行高 20px，行间距 10px。
pub fn checkbox(
    theme: &Theme,
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    checked: bool,
    disabled: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let colors = theme.colors;
    let label: SharedString = label.into();

    let control = div()
        .size(px(18.))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(6.))
        .when(!checked, |el| el.bg(colors.field_bg))
        .when(checked, |el| {
            el.bg(colors.system_accent)
                .child(Icon::NewCheck.view(12., colors.on_accent))
        });

    let control = if disabled {
        control
    } else if checked {
        control.hover(move |style| style.bg(colors.system_accent_hover))
    } else {
        control.hover(move |style| style.bg(colors.hover_bg))
    };

    let row = div()
        .id(id)
        .min_w(px(0.))
        .flex()
        .items_center()
        .gap(px(10.))
        .child(control)
        .child(
            div()
                .min_w(px(0.))
                .flex_1()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_size(ui_rem(14.))
                .line_height(ui_rem(20.))
                .font_weight(FontWeight::NORMAL)
                .text_color(colors.text_base)
                .child(label),
        );

    if disabled {
        row.opacity(0.5).cursor(CursorStyle::OperationNotAllowed)
    } else {
        row.cursor(CursorStyle::PointingHand).on_click(on_click)
    }
}
