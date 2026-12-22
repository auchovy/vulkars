// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    App, ClickEvent, CursorStyle, DispatchPhase, Div, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Stateful, Window, canvas, div, prelude::*, px, relative,
};

use theme::Theme;

use super::state::{SliderDrag, SliderEvent};
use crate::widgets::blur_on_press;

/// 滑块交互区高度、轨道左右留白、轨道高度与圆形手柄直径，对齐 Electron
/// `variant-slider.tsx`，按默认界面字号设计并随界面字号缩放。
const SLIDER_HEIGHT: f32 = 24.;
const SLIDER_PADDING_X: f32 = 9.;
const SLIDER_RAIL_HEIGHT: f32 = 6.;
const SLIDER_THUMB: f32 = 18.;

/// 离散滑块：细轨道上按档位比例定位填充与圆形手柄，点击或拖动松手后提交最近的档位。
///
/// 轨道底色 `active_bg`（layer-03）、填充 `system_accent`、手柄白色并带描边投影；
/// 默认字号下交互区高 24px、左右各留 9px 容纳手柄，轨道高 6px、手柄直径 18px。
/// `drag` 由调用方保存，用于在拖动过程中保留指针比例；交互事件通过
/// `on_event` 回传。
pub fn slider(
    theme: &Theme,
    id: &'static str,
    options: usize,
    selected: usize,
    drag: Option<SliderDrag>,
    on_event: impl Fn(SliderEvent, &mut Window, &mut App) + Clone + 'static,
) -> Stateful<Div> {
    let colors = theme.colors;
    let last = options.saturating_sub(1);
    let selected = selected.min(last);
    let selected_ratio = if last == 0 {
        0.
    } else {
        selected as f32 / last as f32
    };
    let active_ratio = drag
        .and_then(|drag| drag.position)
        .unwrap_or(selected_ratio);
    let dragging = drag.is_some_and(|drag| drag.position.is_some());
    let cursor = if dragging {
        CursorStyle::ClosedHand
    } else {
        CursorStyle::PointingHand
    };
    let height = theme.typography.ui_px(SLIDER_HEIGHT);
    let padding_x = theme.typography.ui_px(SLIDER_PADDING_X);
    let rail_height = theme.typography.ui_px(SLIDER_RAIL_HEIGHT);
    let thumb_size = theme.typography.ui_px(SLIDER_THUMB);
    let track: Rc<Cell<Option<(f32, f32)>>> = Rc::new(Cell::new(None));
    let press_index: Rc<Cell<Option<usize>>> = Rc::new(Cell::new(None));

    let down_track = track.clone();
    let press_slot = press_index.clone();
    let press_event = on_event.clone();
    let on_mouse_down = move |event: &MouseDownEvent, window: &mut Window, cx: &mut App| {
        let Some((track_x, track_width)) = down_track.get() else {
            return;
        };
        blur_on_press(window, cx);
        cx.stop_propagation();
        let ratio = slider_ratio_at(event.position.x.as_f32(), track_x, track_width);
        let index = slider_nearest(ratio, last);
        press_slot.set(Some(index));
        press_event(
            SliderEvent::Drag {
                drag: SliderDrag {
                    position: Some(ratio),
                },
                index,
            },
            window,
            cx,
        );
    };

    let click_slot = press_index;
    let click_drag = drag;
    let click_event = on_event.clone();
    let on_click = move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
        let Some(index) = click_slot.take() else {
            return;
        };
        // 同一帧内完成的快速点击来不及注册 window 监听，由这里兜底提交；
        // 正常点击由松手监听提交，此时 drag 已在渲染前写入，避免重复。
        if click_drag.is_none() {
            click_event(SliderEvent::Commit(index), window, cx);
        }
    };

    let paint_drag = drag;
    let canvas_track = track.clone();
    let move_track = track;
    let paint_event = on_event.clone();
    let input_layer = canvas(
        move |bounds, _, _| {
            canvas_track.set(Some((bounds.origin.x.as_f32(), bounds.size.width.as_f32())));
        },
        move |_, _, window, _| {
            let Some(drag) = paint_drag else {
                return;
            };
            if drag.position.is_none() {
                return;
            }
            let move_event = paint_event.clone();
            let drag_track = move_track.clone();
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                if phase != DispatchPhase::Bubble {
                    return;
                }
                if !event.dragging() {
                    move_event(SliderEvent::Cancel, window, cx);
                    return;
                }
                let Some((track_x, track_width)) = drag_track.get() else {
                    return;
                };
                let ratio = slider_ratio_at(event.position.x.as_f32(), track_x, track_width);
                move_event(
                    SliderEvent::Drag {
                        drag: SliderDrag {
                            position: Some(ratio),
                        },
                        index: slider_nearest(ratio, last),
                    },
                    window,
                    cx,
                );
            });
            let up_event = paint_event.clone();
            let up_track = move_track;
            window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                if phase != DispatchPhase::Bubble || event.button != MouseButton::Left {
                    return;
                }
                let Some((track_x, track_width)) = up_track.get() else {
                    return;
                };
                let ratio = slider_ratio_at(event.position.x.as_f32(), track_x, track_width);
                up_event(SliderEvent::Commit(slider_nearest(ratio, last)), window, cx);
            });
        },
    )
    .absolute()
    .top(px(0.))
    .left(px(0.))
    .size_full();

    let fill = div()
        .absolute()
        .top(px(0.))
        .bottom(px(0.))
        .left(px(0.))
        .w(relative(active_ratio))
        .rounded(px(999.))
        .bg(colors.system_accent);
    let thumb = div()
        .absolute()
        .top(px((rail_height - thumb_size) / 2.))
        .left(relative(active_ratio))
        .ml(px(-thumb_size / 2.))
        .size(px(thumb_size))
        .rounded(px(999.))
        .bg(colors.on_accent)
        .shadow(theme.slider_thumb_shadow());

    div()
        .id(id)
        .h(px(height))
        .w_full()
        .flex()
        .items_center()
        .px(px(padding_x))
        .cursor(cursor)
        .on_mouse_down(MouseButton::Left, on_mouse_down)
        .on_click(on_click)
        .child(
            div()
                .relative()
                .h(px(rail_height))
                .w_full()
                .rounded(px(999.))
                .bg(colors.active_bg)
                .child(input_layer)
                .child(fill)
                .child(thumb),
        )
}

/// 把指针窗口横坐标换算成轨道比例并限制在 0..=1。
fn slider_ratio_at(pointer_x: f32, track_x: f32, track_width: f32) -> f32 {
    if track_width <= 0. {
        return 0.;
    }
    ((pointer_x - track_x) / track_width).clamp(0., 1.)
}

fn slider_nearest(ratio: f32, last: usize) -> usize {
    if last == 0 {
        return 0;
    }
    ((ratio * last as f32).round() as usize).min(last)
}
