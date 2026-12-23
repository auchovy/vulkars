// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 纵向滚动条：贴在滚动容器右缘的轨道与拇指，支持拖动拇指与点击轨道定位。
//!
//! 滚动度量与滚动位置由调用方提供：`metrics` 每帧读取视口高度、滚动范围
//! 与偏移，`on_event` 把指针位置换算出的目标偏移交回调用方写回滚动位置。
//! 拇指在绘制阶段按度量定位，因此被虚拟列表缓存的行也能随滚动更新。

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    App, Bounds, Corners, DispatchPhase, Div, ElementId, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Pixels, Stateful, Window, canvas, div, fill, point,
    prelude::*, px, size,
};

use theme::Theme;

use crate::widgets::blur_on_press;

/// 贴右缘覆盖在内容之上的命中区宽度。
const BAR_WIDTH: f32 = 10.;
/// 拇指宽度。
const THUMB_WIDTH: f32 = 4.;
/// 轨道与容器上下边缘的留白。
const TRACK_INSET: f32 = 2.;
/// 拇指最小高度，避免长内容下拇指退化成一条线。
const MIN_THUMB: f32 = 24.;
/// 滚动范围不超过该值时不显示滚动条。
const MIN_SCROLLABLE: f32 = 0.5;

/// 滚动度量：视口高度、可滚动范围与当前偏移，单位均为逻辑像素。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScrollMetrics {
    /// 滚动容器的视口高度；内容高度等于视口高度加 [`Self::max`]。
    pub viewport: f32,
    /// 可滚动范围；不大于 0 表示内容没有溢出。
    pub max: f32,
    /// 当前距顶部偏移；0 为最顶部。
    pub offset: f32,
}

/// 滚动条的拖动状态；由调用方持有并在渲染之间传回。
#[derive(Clone, Default)]
pub struct ScrollBarDrag(Rc<Cell<Option<f32>>>);

impl ScrollBarDrag {
    /// 指针相对拇指顶部的抓取偏移；`Some` 表示正在拖动。
    fn grab(&self) -> Option<f32> {
        self.0.get()
    }

    /// 是否正按住滚动条拖动；调用方据此在松手事件丢失时解除冻结。
    pub fn is_dragging(&self) -> bool {
        self.0.get().is_some()
    }

    fn begin(&self, grab: f32) {
        self.0.set(Some(grab));
    }

    fn end(&self) {
        self.0.set(None);
    }
}

/// 滚动条的指针交互事件。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ScrollBarEvent {
    /// 拖动中（含按下拇指与点击轨道）：`offset` 为请求的距顶部偏移。
    Drag { offset: f32 },
    /// 松手：`offset` 为最终偏移，本次拖动结束。
    Release { offset: f32 },
}

impl ScrollBarEvent {
    /// 事件请求的距顶部偏移。
    pub fn offset(self) -> f32 {
        match self {
            Self::Drag { offset } | Self::Release { offset } => offset,
        }
    }
}

/// 拇指在轨道内的几何关系。
struct Thumb {
    track: f32,
    height: f32,
    top: f32,
    max: f32,
}

impl Thumb {
    /// 按度量计算拇指位置与高度；内容没有溢出时返回 `None`。
    fn new(track: f32, metrics: ScrollMetrics) -> Option<Self> {
        if metrics.max <= MIN_SCROLLABLE || track <= 0. {
            return None;
        }
        let viewport = metrics.viewport.max(1.);
        let ratio = viewport / (viewport + metrics.max);
        let height = (track * ratio).clamp(MIN_THUMB.min(track), track);
        let top =
            Self::travel(track, height) * (metrics.offset / metrics.max).clamp(0., 1.);
        Some(Self {
            track,
            height,
            top,
            max: metrics.max,
        })
    }

    /// 拇指在轨道内可移动的距离。
    fn travel(track: f32, height: f32) -> f32 {
        (track - height).max(0.)
    }

    /// 拇指顶部落在 `top` 时请求的内容偏移。
    fn offset_at(&self, top: f32) -> f32 {
        let travel = Self::travel(self.track, self.height);
        if travel <= 0. {
            return 0.;
        }
        top.clamp(0., travel) / travel * self.max
    }
}

/// 纵向滚动条：贴在 `relative` 容器右缘，按 `metrics` 绘制拇指。
///
/// 命中区始终存在但只在内容溢出时响应指针，没有滚动条时不打断右缘内容
/// 的点击与悬停。`drag` 由调用方跨帧保存，`on_event` 在拖动与松手时
/// 回传目标偏移。
pub fn scroll_bar(
    theme: &Theme,
    id: impl Into<ElementId>,
    drag: ScrollBarDrag,
    metrics: impl Fn() -> ScrollMetrics + 'static,
    on_event: impl Fn(ScrollBarEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let colors = theme.colors;
    let thumb_width = theme.typography.ui_px(THUMB_WIDTH);
    let read: Rc<dyn Fn() -> ScrollMetrics> = Rc::new(metrics);
    let emit: Rc<dyn Fn(ScrollBarEvent, &mut Window, &mut App)> = Rc::new(on_event);
    // 绘制阶段记录的命中区 bounds，按下与拖动据此把指针位置换算成偏移。
    let area: Rc<Cell<Option<Bounds<Pixels>>>> = Rc::new(Cell::new(None));

    let down_drag = drag.clone();
    let down_read = read.clone();
    let down_area = area.clone();
    let down_emit = emit.clone();
    let on_mouse_down =
        move |event: &MouseDownEvent, window: &mut Window, cx: &mut App| {
            let Some(bounds) = down_area.get() else {
                return;
            };
            let Some(thumb) = Thumb::new(bounds.size.height.as_f32(), down_read()) else {
                return;
            };
            blur_on_press(window, cx);
            cx.stop_propagation();
            let pointer = event.position.y.as_f32() - bounds.origin.y.as_f32();
            // 拇指之外的按下先把拇指中心移到指针处，再以中心为抓取点继续拖动。
            let grab = pointer - thumb.top;
            let grab = if (0.0..=thumb.height).contains(&grab) {
                grab
            } else {
                thumb.height * 0.5
            };
            down_drag.begin(grab);
            down_emit(
                ScrollBarEvent::Drag {
                    offset: thumb.offset_at(pointer - grab),
                },
                window,
                cx,
            );
        };

    let paint_drag = drag;
    let paint_read = read;
    let paint_area = area.clone();
    let paint_emit = emit;
    let paint_layer = canvas(
        |_, _, _| {},
        move |bounds: Bounds<Pixels>, _, window: &mut Window, _| {
            paint_area.set(Some(bounds));
            if paint_drag.grab().is_some() {
                watch_drag(&paint_drag, &paint_read, &paint_area, &paint_emit, window);
            }
            let metrics = paint_read();
            let Some(thumb) = Thumb::new(bounds.size.height.as_f32(), metrics) else {
                return;
            };
            let active = paint_drag.grab().is_some();
            let hovered = bounds.contains(&window.mouse_position());
            let color = if active || hovered {
                colors.scrollbar_thumb_active
            } else {
                colors.scrollbar_thumb
            };
            let thumb_bounds = Bounds::new(
                point(
                    bounds.right() - px(thumb_width),
                    bounds.origin.y + px(thumb.top),
                ),
                size(px(thumb_width), px(thumb.height)),
            );
            window.paint_quad(
                fill(thumb_bounds, color)
                    .corner_radii(Corners::all(px(thumb_width * 0.5))),
            );
        },
    );
    div()
        .id(id)
        .absolute()
        .top(px(theme.typography.ui_px(TRACK_INSET)))
        .bottom(px(theme.typography.ui_px(TRACK_INSET)))
        .right(px(0.))
        .w(px(theme.typography.ui_px(BAR_WIDTH)))
        .on_mouse_down(MouseButton::Left, on_mouse_down)
        .child(paint_layer.absolute().top(px(0.)).left(px(0.)).size_full())
}

/// 拖动期间在窗口层面跟踪指针移动与松开；每一帧重绘重新注册当帧监听。
fn watch_drag(
    drag: &ScrollBarDrag,
    read: &Rc<dyn Fn() -> ScrollMetrics>,
    area: &Rc<Cell<Option<Bounds<Pixels>>>>,
    emit: &Rc<dyn Fn(ScrollBarEvent, &mut Window, &mut App)>,
    window: &mut Window,
) {
    let move_drag = drag.clone();
    let move_read = read.clone();
    let move_area = area.clone();
    let move_emit = emit.clone();
    // 新的按下意味着上一次手势已经结束：松手事件丢失时（指针在窗口外松开）
    // 不至于让残留的抓取偏移把后续拖动也当成滚动条拖动。
    let press_drag = drag.clone();
    window.on_mouse_event(move |_: &MouseDownEvent, phase, _, _| {
        if phase == DispatchPhase::Bubble {
            press_drag.end();
        }
    });
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble {
            return;
        }
        let Some(grab) = move_drag.grab() else {
            return;
        };
        // 按键已经松开时收尾，避免指针移到窗口外时拖动卡住。
        if !event.dragging() {
            move_drag.end();
            return;
        }
        if let Some(offset) = drag_offset(
            event.position.y.as_f32(),
            grab,
            move_area.get(),
            move_read(),
        ) {
            move_emit(ScrollBarEvent::Drag { offset }, window, cx);
        }
    });
    let up_drag = drag.clone();
    let up_read = read.clone();
    let up_area = area.clone();
    let up_emit = emit.clone();
    window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble || event.button != MouseButton::Left {
            return;
        }
        let Some(grab) = up_drag.grab() else {
            return;
        };
        up_drag.end();
        if let Some(offset) =
            drag_offset(event.position.y.as_f32(), grab, up_area.get(), up_read())
        {
            up_emit(ScrollBarEvent::Release { offset }, window, cx);
        }
    });
}

/// 指针窗口纵坐标换算成拖动请求的内容偏移。
fn drag_offset(
    pointer_y: f32,
    grab: f32,
    area: Option<Bounds<Pixels>>,
    metrics: ScrollMetrics,
) -> Option<f32> {
    let bounds = area?;
    let thumb = Thumb::new(bounds.size.height.as_f32(), metrics)?;
    Some(thumb.offset_at(pointer_y - bounds.origin.y.as_f32() - grab))
}
