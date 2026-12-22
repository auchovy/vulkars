// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use gpui::{Div, ElementId, MouseButton, Stateful, div, prelude::*};

use theme::Theme;

use super::blur_on_press;

/// 模态浮层遮罩：铺满相对定位容器、居中承托面板，并拦截背景命中与鼠标按下。
///
/// 遮罩与面板内的按下都在冒泡阶段收口，背景元素和窗口级鼠标监听
/// （例如会话页的选区层）都不会收到事件。点击遮罩空白处由调用方
/// 挂在返回的遮罩上的 `on_click` 处理。
pub fn overlay(theme: &Theme, id: impl Into<ElementId>) -> Stateful<Div> {
    let id = id.into();
    div()
        .id(id)
        .absolute()
        .inset_0()
        .occlude()
        .flex()
        .items_center()
        .justify_center()
        .bg(theme.colors.scrim)
        .on_mouse_down(MouseButton::Left, |_, window, cx| {
            blur_on_press(window, cx);
            cx.stop_propagation();
        })
        .on_mouse_down(MouseButton::Right, |_, window, cx| {
            blur_on_press(window, cx);
            cx.stop_propagation();
        })
        .on_click(|_, _, cx| cx.stop_propagation())
}
