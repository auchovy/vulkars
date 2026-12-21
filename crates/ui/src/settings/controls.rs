// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 设置页行内控件：开关、分段选择、文字按钮与循环按钮。

use gpui::{
    App, ClickEvent, Div, ElementId, SharedString, Stateful, Window, div, prelude::*, px,
};

use crate::theme::Theme;

/// 开关控件；点击后由调用方把取反后的值写回状态。
pub fn toggle(
    theme: &Theme,
    id: impl Into<ElementId>,
    checked: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    div()
        .id(id)
        .w(px(34.))
        .h(px(20.))
        .px(px(2.))
        .flex_shrink_0()
        .flex()
        .items_center()
        .rounded_full()
        .cursor_pointer()
        .bg(if checked {
            theme.colors.accent
        } else {
            theme.colors.active_bg
        })
        .when(checked, |el| el.justify_end())
        .on_click(on_click)
        .child(
            div()
                .size(px(16.))
                .rounded_full()
                .bg(if checked {
                    theme.colors.main_bg
                } else {
                    theme.colors.text_muted
                }),
        )
}

/// 分段选择控件；`on_select` 收到被点击选项对应的值。
pub fn segmented<T>(
    theme: &Theme,
    id: &'static str,
    selected: T,
    options: &[(T, &'static str)],
    on_select: impl Fn(T, &mut Window, &mut App) + Clone + 'static,
) -> Div
where
    T: Copy + PartialEq + 'static,
{
    let mut control = div().flex().flex_row().items_center().gap_1();
    for (index, (value, label)) in options.iter().enumerate() {
        let value = *value;
        let selected_option = value == selected;
        let on_select = on_select.clone();
        control = control.child(
            div()
                .id((id, index))
                .h(px(26.))
                .px_2()
                .flex()
                .flex_shrink_0()
                .items_center()
                .rounded_md()
                .text_size(px(12.))
                .cursor_pointer()
                .when(selected_option, |el| {
                    el.bg(theme.colors.accent)
                        .text_color(theme.colors.main_bg)
                })
                .when(!selected_option, |el| {
                    el.text_color(theme.colors.text_secondary)
                        .hover(|style| style.bg(theme.colors.hover_bg))
                })
                .on_click(move |_, window, cx| on_select(value, window, cx))
                .child(*label),
        );
    }
    control
}

/// 文字按钮，用于重置、清除等页内操作。
pub fn action_button(
    theme: &Theme,
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    div()
        .id(id)
        .h(px(26.))
        .px_2()
        .flex_shrink_0()
        .flex()
        .items_center()
        .rounded_md()
        .border_1()
        .border_color(theme.colors.hairline)
        .text_size(px(12.))
        .text_color(theme.colors.text_row)
        .cursor_pointer()
        .hover(|style| style.bg(theme.colors.hover_bg))
        .on_click(on_click)
        .child(label.into())
}

/// 跳转到另一设置分页的文字按钮，视觉与 [`action_button`] 一致。
pub fn navigate_button(
    theme: &Theme,
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    action_button(theme, id, label, on_click)
}

/// 下一项循环按钮，用于档位或音效这类固定选项。
pub fn cycle_button(
    theme: &Theme,
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    div()
        .id(id)
        .h(px(26.))
        .px_2()
        .flex_shrink_0()
        .flex()
        .items_center()
        .gap_1()
        .rounded_md()
        .border_1()
        .border_color(theme.colors.hairline)
        .bg(theme.colors.main_bg)
        .text_size(px(12.))
        .text_color(theme.colors.text_row)
        .cursor_pointer()
        .hover(|style| style.bg(theme.colors.hover_bg))
        .on_click(on_click)
        .child(label.into())
        .child(
            div()
                .text_size(px(10.))
                .text_color(theme.colors.text_muted)
                .child("▾"),
        )
}
