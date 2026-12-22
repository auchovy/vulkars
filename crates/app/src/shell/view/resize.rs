// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 可复用的面板宽度拖动手柄，对应 Electron `resize-handle`。
//!
//! 热区是贴缝居中的 8px 透明条，悬停或拖动时显示居中的 4×40 圆角胶囊；
//! 手柄只回传事件，宽度与拖动状态由调用方维护。

use gpui::{
    App, CursorStyle, DispatchPhase, Div, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, Window, canvas, deferred, div, prelude::*, px,
};

use theme::Theme;
use ui::widgets::blur_on_press;

/// 水平拖动手柄贴在分隔缝的哪一侧。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResizeEdge {
    /// 贴左缘：向右拖动缩小被调整的面板宽度。
    Start,
    /// 贴右缘：向右拖动放大被调整的面板宽度。
    End,
}

/// 拖动手柄回传的事件。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ResizeEvent {
    /// 按下左键开始拖动，携带按下时的窗口横坐标。
    Start(f32),
    /// 左键拖动中的当前窗口横坐标。
    Move(f32),
    /// 松开左键结束拖动。
    End,
}

/// 可拖动侧面板的尺寸与手柄配置。
pub struct PanelResize {
    pub id: &'static str,
    pub width: Pixels,
    pub edge: ResizeEdge,
    pub dragging: bool,
    /// 覆盖层打开时关闭手柄，避免延迟绘制的手柄盖在弹窗之上。
    pub enabled: bool,
    /// 动画期间被裁切的固定宽度内容贴右缘（右侧面板），否则贴左缘（左侧栏）。
    pub anchor_end: bool,
}

/// 渲染可拖动调整宽度的侧面板容器：固定宽度、贴边手柄与面板内容。
///
/// 内容被限制在容器宽度内裁切，侧栏开合动画改变容器宽度时，固定宽度的
/// 内容不会溢出到相邻区域；拖动手柄位于裁切层之外，不受影响。
pub fn panel(
    theme: &Theme,
    resize: PanelResize,
    on_event: impl Fn(ResizeEvent, &mut Window, &mut App) + Clone + 'static,
    content: impl IntoElement,
) -> Div {
    div()
        .relative()
        .flex()
        .w(resize.width)
        .h_full()
        .flex_shrink_0()
        .child(
            div()
                .flex()
                .w_full()
                .h_full()
                .overflow_hidden()
                .when(resize.anchor_end, |el| el.justify_end())
                .child(content),
        )
        .when(resize.enabled, |el| {
            el.child(handle(
                theme,
                resize.id,
                resize.edge,
                resize.dragging,
                on_event,
            ))
        })
}

/// 渲染一个水平面板宽度拖动手柄；`on_event` 在按下、移动与松开时回调。
pub fn handle(
    theme: &Theme,
    id: &'static str,
    edge: ResizeEdge,
    dragging: bool,
    on_event: impl Fn(ResizeEvent, &mut Window, &mut App) + Clone + 'static,
) -> impl IntoElement {
    let pill = div()
        .w(px(4.))
        .h(px(40.))
        .flex_shrink_0()
        .rounded_full()
        .bg(if dragging {
            theme.colors.text_base
        } else {
            theme.colors.border_strong
        })
        .when(!dragging, |el| {
            el.opacity(0.).group_hover(id, |style| style.opacity(1.))
        });

    let press = on_event.clone();
    let motion = on_event.clone();
    let release = on_event;
    let strip = div()
        .id(id)
        .group(id)
        .absolute()
        .top(px(0.))
        .bottom(px(0.))
        .w(px(8.))
        .flex()
        .items_center()
        .justify_center()
        .cursor_ew_resize()
        .occlude()
        .when(edge == ResizeEdge::End, |el| el.right(px(-4.)))
        .when(edge == ResizeEdge::Start, |el| el.left(px(-4.)))
        .on_mouse_down(
            MouseButton::Left,
            move |event: &MouseDownEvent, window, cx| {
                if event.click_count > 1 {
                    return;
                }
                blur_on_press(window, cx);
                cx.stop_propagation();
                let x = event.position.x.as_f32();
                press(ResizeEvent::Start(x), window, cx);
            },
        )
        .child(pill)
        .child(
            canvas(
                |_, _, _| {},
                move |_, _, window, _| {
                    if dragging {
                        window.set_window_cursor_style(CursorStyle::ResizeLeftRight);
                    }
                    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                        if phase != DispatchPhase::Bubble {
                            return;
                        }
                        if !event.dragging() {
                            return;
                        }
                        let x = event.position.x.as_f32();
                        motion(ResizeEvent::Move(x), window, cx);
                    });
                    window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                        if phase != DispatchPhase::Bubble {
                            return;
                        }
                        if event.button != MouseButton::Left {
                            return;
                        }
                        release(ResizeEvent::End, window, cx);
                    });
                },
            )
            .absolute()
            .top(px(0.))
            .left(px(0.))
            .size_full(),
        );

    deferred(strip)
}
