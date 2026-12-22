// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 覆盖可选区可视区的选择层：记录视口并统一监听窗口鼠标事件。

use std::rc::Rc;

use gpui::{
    App, DispatchPhase, IntoElement, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Window, canvas,
    prelude::*,
};

use super::state::{SelectionEvent, SelectionHandle};

/// 覆盖可视区的选择层：记录视口 bounds 并统一监听窗口鼠标事件。
///
/// 调用方需要把它放进铺满可选区的绝对定位容器里。
pub fn layer(
    selection: SelectionHandle,
    on_event: impl Fn(SelectionEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let viewport_selection = selection.clone();
    let handler: Rc<dyn Fn(SelectionEvent, &mut Window, &mut App)> = Rc::new(on_event);
    canvas(
        move |bounds, _window, _cx| {
            viewport_selection.set_viewport(bounds);
        },
        move |_, (), window, _cx| {
            let down_selection = selection.clone();
            let on_down = handler.clone();
            window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                if phase != DispatchPhase::Bubble {
                    return;
                }
                for change in down_selection.mouse_down(event) {
                    on_down(change, window, cx);
                }
            });
            let move_selection = selection.clone();
            let on_move = handler.clone();
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                if phase != DispatchPhase::Bubble {
                    return;
                }
                if move_selection.mouse_move(event) {
                    on_move(SelectionEvent::Changed, window, cx);
                }
            });
            let up_selection = selection;
            let on_up = handler;
            window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                if phase != DispatchPhase::Bubble {
                    return;
                }
                if up_selection.mouse_up(event) {
                    on_up(SelectionEvent::Changed, window, cx);
                }
            });
        },
    )
    .size_full()
}
