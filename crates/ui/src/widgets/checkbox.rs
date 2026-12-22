// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use gpui::{
    App, ClickEvent, CursorStyle, Div, ElementId, FontWeight, SharedString, Stateful, Window, div,
    prelude::*, px,
};

use theme::{Theme, ui_rem};

/// 复选框：控件 16×16、圆角 --radius-sm (6px)、1px 边框 border-base（悬停 border-strong），
/// 选中底色 --v2-system-accent（悬停 system-accent-hover），勾选标记取 --v2-grey-50。
/// 标签 12px、行高 18px（12 × --line-height-large 150%）、行间距 12px。
/// 来源 checkbox.css [data-component="checkbox"]。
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
        .size(px(16.))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(6.))
        .when(!checked, |el| {
            el.border(px(1.)).border_color(colors.border_base)
        })
        .when(checked, |el| el.bg(colors.system_accent))
        .when(checked, |el| {
            el.child(
                div()
                    .text_size(ui_rem(11.))
                    .line_height(ui_rem(12.))
                    .text_color(colors.on_accent)
                    .child("✓"),
            )
        });

    let control = if disabled {
        control
    } else if checked {
        control.hover(move |style| style.bg(colors.system_accent_hover))
    } else {
        control.hover(move |style| {
            style
                .border_color(colors.border_strong)
                .bg(colors.overlay_hover)
        })
    };

    let row = div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(12.))
        .child(control)
        .child(
            div()
                .text_size(ui_rem(12.))
                .line_height(ui_rem(18.))
                .font_weight(FontWeight::NORMAL)
                .text_color(colors.text_base)
                .child(label),
        );

    if disabled {
        row.opacity(0.5).cursor(CursorStyle::OperationNotAllowed)
    } else {
        row.on_click(on_click)
    }
}
