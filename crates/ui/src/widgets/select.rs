// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use gpui::{
    Anchor, AnchoredPositionMode, App, Div, MouseButton, MouseDownEvent, SharedString, Stateful,
    Window, anchored, deferred, div, point, prelude::*, px,
};

use theme::{Theme, ui_rem};

use crate::icons::Icon;

use super::{blur_on_press, list_row, popover};

/// 下拉选择器：30px 触发器显示当前值，点击后在右下方弹出选项列表。
///
/// 展开状态由调用方保存；触发器按下时先于面板的 `on_mouse_down_out`
/// 收口事件，因此再次点击触发器只会切换自身而不会被外部点击先关闭。
pub fn select(
    theme: &Theme,
    id: &'static str,
    value: impl Into<SharedString>,
    open: bool,
    options: &[&str],
    selected: usize,
    on_toggle: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
    on_select: impl Fn(usize, &mut Window, &mut App) + Clone + 'static,
    on_dismiss: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let colors = theme.colors;
    let value: SharedString = value.into();
    let trigger = div()
        .id(format!("{id}-trigger"))
        .h(px(30.))
        .min_w(px(160.))
        .px(px(10.))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(8.))
        .rounded(px(8.))
        .border_1()
        .border_color(colors.border_muted)
        .bg(if open {
            colors.active_bg
        } else {
            colors.neutral_bg
        })
        .cursor_pointer()
        .text_size(ui_rem(12.))
        .line_height(ui_rem(20.))
        .text_color(colors.neutral_fg)
        .hover(move |style| style.bg(colors.neutral_hover_bg))
        .capture_any_mouse_down(move |event, window, cx| {
            if event.button != MouseButton::Left {
                return;
            }
            blur_on_press(window, cx);
            cx.stop_propagation();
            on_toggle(event, window, cx);
        })
        .child(div().flex_1().min_w(px(0.)).child(value))
        .child(Icon::NewChevronDown.view(14., colors.text_muted));

    let panel = popover(theme, format!("{id}-panel"))
        .min_w(px(160.))
        .max_w(px(320.))
        .p(px(4.))
        .gap(px(2.))
        .on_mouse_down_out(on_dismiss)
        .children(options.iter().enumerate().map(|(index, label)| {
            let on_select = on_select.clone();
            list_row(
                theme,
                format!("{id}-option-{index}"),
                *label,
                index == selected,
                false,
                move |_, window, cx| on_select(index, window, cx),
            )
        }));

    div()
        .id(format!("{id}-select"))
        .relative()
        .flex()
        .flex_shrink_0()
        .items_start()
        .child(trigger)
        .when(open, |el| {
            el.child(
                deferred(
                    anchored()
                        .anchor(Anchor::TopLeft)
                        .offset(point(px(0.), px(34.)))
                        .position_mode(AnchoredPositionMode::Local)
                        .snap_to_window_with_margin(px(8.))
                        .child(panel),
                )
                .with_priority(1),
            )
        })
}
