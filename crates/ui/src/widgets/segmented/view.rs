// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AnimationExt, App, BoxShadow, CursorStyle, DispatchPhase, Div, FontWeight, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Rgba, SharedString, SpringAnimation,
    SpringConfig, SpringPlayback, Stateful, Window, canvas, div, prelude::*, px,
};

use theme::{Theme, ui_rem};

use super::state::{SegmentedDrag, SegmentedEvent};
use crate::widgets::blur_on_press;

/// 分段控件轨道高度、内边距、每项宽度与圆角。
const SEGMENT_HEIGHT: f32 = 32.;
const SEGMENT_PADDING: f32 = 3.;
const SEGMENT_ITEM_HEIGHT: f32 = SEGMENT_HEIGHT - SEGMENT_PADDING * 2.;
const SEGMENT_ITEM_WIDTH: f32 = 64.;
const SEGMENT_RADIUS: f32 = 10.;
const SEGMENT_SLIDER_RADIUS: f32 = 8.;
/// 指针移动超过该距离后视为拖动，否则按点击处理。
const SEGMENT_DRAG_THRESHOLD: f32 = 3.;
/// 滑块吸附的弹簧参数：临界阻尼，无回弹。
const SEGMENT_SPRING: SpringConfig = SpringConfig::new(600., 50., 1.);

/// 分段控件：圆角轨道内带一个可拖动的选中滑块，点击或拖动松手后吸附到
/// 最近的选项。轨道高 32px、内边距 3px、每项宽 64px；选中滑块底色
/// `segmented_pill`、选中文字 `text_base`、未选中文字 `text_secondary`，
/// 未选中项悬停底色 `segmented_hover`。
///
/// `drag` 由调用方保存，用于在拖动过程中保留抓取偏移并驱动连续位置。
/// 交互事件通过 `on_event` 回传：按下与拖动中发送 [`SegmentedEvent::Drag`]，
/// 点击或松手发送 [`SegmentedEvent::Commit`]，中途失焦发送
/// [`SegmentedEvent::Cancel`]。
pub fn segmented(
    theme: &Theme,
    id: &'static str,
    options: &[&str],
    selected: usize,
    drag: Option<SegmentedDrag>,
    on_event: impl Fn(SegmentedEvent, &mut Window, &mut App) + Clone + 'static,
) -> Stateful<Div> {
    let colors = theme.colors;
    let max_position = options.len().saturating_sub(1) as f32;
    let selected = selected.min(options.len().saturating_sub(1));
    let slider_position = drag
        .and_then(|drag| drag.position)
        .unwrap_or(selected as f32);
    let active_index = slider_position.round().clamp(0., max_position) as usize;
    let dragging = drag.is_some_and(|drag| drag.position.is_some());
    let cursor = if dragging {
        CursorStyle::ClosedHand
    } else {
        CursorStyle::PointingHand
    };
    let origin: Rc<Cell<Option<f32>>> = Rc::new(Cell::new(None));

    let canvas_origin = origin.clone();
    let down_origin = origin.clone();
    let press_event = on_event.clone();
    let on_mouse_down = move |event: &MouseDownEvent, window: &mut Window, cx: &mut App| {
        let Some(track_origin) = down_origin.get() else {
            return;
        };
        blur_on_press(window, cx);
        cx.stop_propagation();
        let pointer_x = event.position.x.as_f32();
        let local_x = pointer_x - track_origin;
        let press_index = ((local_x - SEGMENT_PADDING) / SEGMENT_ITEM_WIDTH)
            .floor()
            .clamp(0., max_position) as usize;
        let slider_left = SEGMENT_PADDING + selected as f32 * SEGMENT_ITEM_WIDTH;
        let grab = if local_x >= slider_left && local_x <= slider_left + SEGMENT_ITEM_WIDTH {
            local_x - slider_left
        } else {
            SEGMENT_ITEM_WIDTH / 2.
        };
        press_event(
            SegmentedEvent::Drag(SegmentedDrag {
                grab,
                press_x: pointer_x,
                press_index,
                track_x: track_origin,
                position: None,
            }),
            window,
            cx,
        );
    };

    let paint_drag = drag;
    let paint_event = on_event.clone();
    let input_layer = canvas(
        move |bounds, _, _| {
            canvas_origin.set(Some(bounds.origin.x.as_f32()));
        },
        move |_, _, window, _| {
            let Some(drag) = paint_drag else {
                return;
            };
            let move_event = paint_event.clone();
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                if phase != DispatchPhase::Bubble {
                    return;
                }
                if !event.dragging() {
                    move_event(SegmentedEvent::Cancel, window, cx);
                    return;
                }
                let pointer_x = event.position.x.as_f32();
                if drag.position.is_none()
                    && (pointer_x - drag.press_x).abs() <= SEGMENT_DRAG_THRESHOLD
                {
                    return;
                }
                let position = slider_position_at(&drag, pointer_x, max_position);
                let next = SegmentedDrag {
                    position: Some(position),
                    ..drag
                };
                move_event(SegmentedEvent::Drag(next), window, cx);
            });
            window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                if phase != DispatchPhase::Bubble || event.button != MouseButton::Left {
                    return;
                }
                let pointer_x = event.position.x.as_f32();
                let moved = drag.position.is_some()
                    || (pointer_x - drag.press_x).abs() > SEGMENT_DRAG_THRESHOLD;
                let index = if moved {
                    slider_position_at(&drag, pointer_x, max_position).round() as usize
                } else {
                    drag.press_index
                };
                paint_event(SegmentedEvent::Commit(index), window, cx);
            });
        },
    )
    .absolute()
    .top(px(0.))
    .left(px(0.))
    .size_full();

    let slider = div()
        .absolute()
        .top(px(SEGMENT_PADDING))
        .h(px(SEGMENT_ITEM_HEIGHT))
        .w(px(SEGMENT_ITEM_WIDTH))
        .rounded(px(SEGMENT_SLIDER_RADIUS))
        .bg(colors.segmented_pill)
        .shadow(vec![
            BoxShadow::new(px(0.), px(1.), colors.border_muted.into()).blur_radius(px(2.)),
            inset_hairline(colors.border_muted),
        ])
        .with_spring(
            (id, 1usize),
            segmented_spring(slider_position, dragging),
            move |el, position| el.left(px(SEGMENT_PADDING + position * SEGMENT_ITEM_WIDTH)),
        );

    let track = options.iter().enumerate().fold(
        div()
            .id((id, 0usize))
            .relative()
            .w(px(
                options.len() as f32 * SEGMENT_ITEM_WIDTH + SEGMENT_PADDING * 2.
            ))
            .h(px(SEGMENT_HEIGHT))
            .p(px(SEGMENT_PADDING))
            .flex()
            .items_center()
            .rounded(px(SEGMENT_RADIUS))
            .bg(colors.segmented_track)
            .cursor(cursor)
            .on_mouse_down(MouseButton::Left, on_mouse_down)
            .child(input_layer)
            .child(slider),
        |track, (index, label)| {
            let label: SharedString = (*label).to_owned().into();
            let active = index == active_index;
            let commit_event = on_event.clone();
            let click_drag = drag;
            let item = div()
                .id((id, 2 + index))
                .h(px(SEGMENT_ITEM_HEIGHT))
                .w(px(SEGMENT_ITEM_WIDTH))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(SEGMENT_SLIDER_RADIUS))
                .text_size(ui_rem(13.))
                .line_height(ui_rem(20.))
                .font_weight(if active {
                    FontWeight::MEDIUM
                } else {
                    FontWeight::NORMAL
                })
                .text_color(if active {
                    colors.text_base
                } else {
                    colors.text_secondary
                })
                .cursor(cursor)
                .hover(move |style| {
                    if active {
                        style
                    } else {
                        style
                            .bg(colors.segmented_hover)
                            .text_color(colors.text_base)
                    }
                })
                // 按下后同一帧内松开的快速点击来不及注册 window 监听，由 item
                // 的点击兜底提交；正常点击或拖动由全局监听提交，避免重复。
                .on_click(move |_, window, cx| {
                    if click_drag.is_none() {
                        commit_event(SegmentedEvent::Commit(index), window, cx);
                    }
                })
                .child(label);
            track.child(item)
        },
    );
    track
}

/// 按抓取偏移把窗口横坐标换算成滑块左缘所在的连续选项位置。
fn slider_position_at(drag: &SegmentedDrag, pointer_x: f32, max_position: f32) -> f32 {
    ((pointer_x - drag.track_x - drag.grab - SEGMENT_PADDING) / SEGMENT_ITEM_WIDTH)
        .clamp(0., max_position)
}

fn segmented_spring(target: f32, dragging: bool) -> SpringAnimation<f32> {
    let spring = SpringAnimation::new(SEGMENT_SPRING)
        .to(target)
        .with_epsilon(0.002);
    if dragging {
        spring.playback(SpringPlayback::Completed)
    } else {
        spring
    }
}

fn inset_hairline(color: Rgba) -> BoxShadow {
    BoxShadow::new(px(0.), px(0.), color.into())
        .spread_radius(px(0.5))
        .inset()
}
