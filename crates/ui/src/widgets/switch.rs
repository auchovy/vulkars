// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use gpui::{
    App, ClickEvent, CursorStyle, Div, ElementId, FontWeight, SharedString, Stateful, Window, div,
    prelude::*, px,
};

use theme::{Theme, ui_rem};

/// 开关：轨道 24×16、内边距 2px、全圆角（--radius-pill 999px），
/// 关闭态底色 --v2-background-bg-layer-04（send_bg），开启态 --v2-background-bg-accent；
/// 滑块 12×12，关闭态 --v2-grey-200、开启态 --v2-grey-300，右移 8px。
/// 标签 12px、行高 18px、文字 --v2-text-text-faint（text_muted）、间距 8px。
/// 来源 switch.css [data-component="switch"]。
pub fn switch(
    theme: &Theme,
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    checked: bool,
    disabled: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let colors = theme.colors;
    let label: SharedString = label.into();
    let track_bg = if checked {
        colors.accent_bg
    } else {
        colors.send_bg
    };
    let thumb_bg = if checked {
        colors.switch_thumb_on
    } else {
        colors.switch_thumb
    };

    let control = div()
        .w(px(24.))
        .h(px(16.))
        .flex_shrink_0()
        .flex()
        .items_center()
        .p(px(2.))
        .rounded(px(999.))
        .bg(track_bg)
        .child(
            div()
                .size(px(12.))
                .rounded(px(999.))
                .bg(thumb_bg)
                .when(checked, |el| el.ml(px(8.))),
        );

    let row = div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(8.))
        .child(control)
        .child(
            div()
                .text_size(ui_rem(12.))
                .line_height(ui_rem(18.))
                .font_weight(FontWeight::NORMAL)
                .text_color(colors.text_muted)
                .child(label),
        );

    if disabled {
        row.opacity(0.5).cursor(CursorStyle::OperationNotAllowed)
    } else {
        row.on_click(on_click)
    }
}
