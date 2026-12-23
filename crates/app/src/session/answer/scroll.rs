// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 回答页内部固定高度滚动框：最大高度限制、跟随最新、边缘渐隐与滚动条。

use std::cell::Cell;

use gpui::{Div, Rgba, ScrollHandle, SharedString, div, point, prelude::*, px};
use ui::widgets::{ScrollBarDrag, ScrollMetrics, edge_fade_when, scroll_bar};

use super::Ctx;

/// 距顶或底不超过该值即视为已经贴边。
const EDGE_SLACK: f32 = 0.5;
/// 滚动范围不超过该值表示内容没有溢出。
const MIN_OVERFLOW: f32 = 0.5;

/// 一个内部滚动框的句柄、跟随开关与滚动条拖动状态。
///
/// 默认跟随最新：展开时落在底部，内容增长期间保持贴底；用户向上滚动
/// 即停止跟随，滚回底部后重新开启。
pub struct ScrollState {
    handle: ScrollHandle,
    follow: Cell<bool>,
    bar: ScrollBarDrag,
}

impl Default for ScrollState {
    fn default() -> Self {
        Self {
            handle: ScrollHandle::new(),
            follow: Cell::new(true),
            bar: ScrollBarDrag::default(),
        }
    }
}

impl ScrollState {
    /// 滚动条拖动状态；由滚动框跨帧传回滚动条控件。
    fn bar(&self) -> ScrollBarDrag {
        self.bar.clone()
    }

    /// 内容增长时把仍在跟随的视图钉到最新一帧的底部。
    fn pin_to_latest(&self) {
        if self.follow.get() {
            self.handle.scroll_to_bottom();
        }
    }

    /// 处理一次滚轮，返回内部滚动框是否消化了这次滚动。
    ///
    /// 向上滚立即停止跟随，向下滚到底后恢复跟随；已经贴到该方向的边缘时
    /// 不再消化，让滚轮继续驱动外层时间线。`delta_y` 为像素，正值为向上滚。
    /// 事件到达时 gpui 已经应用过本格滚动，下面的状态都是滚完后的落点。
    fn on_wheel(&self, delta_y: f32) -> bool {
        if delta_y == 0. || !self.can_scroll() {
            return false;
        }
        if delta_y > 0. {
            if self.position() <= EDGE_SLACK {
                return false;
            }
            self.follow.set(false);
            true
        } else {
            let end = self.at_end();
            self.follow.set(end);
            !end
        }
    }

    /// 内容是否超出了最大高度；不溢出时滚轮应继续冒泡给外层。
    fn can_scroll(&self) -> bool {
        self.max() > MIN_OVERFLOW
    }

    /// 滚动条度量：视口高度、滚动范围与距顶部偏移。
    fn metrics(&self) -> ScrollMetrics {
        ScrollMetrics {
            viewport: f32::from(self.handle.bounds().size.height),
            max: self.max(),
            offset: self.position(),
        }
    }

    /// 拖动滚动条或点击轨道后的落点；贴到底部时恢复跟随。
    fn scroll_to_offset(&self, offset: f32) {
        let offset = offset.clamp(0., self.max());
        self.handle.set_offset(point(px(0.), px(-offset)));
        self.follow.set(self.at_end());
    }

    /// 当前距顶部偏移；负值与越界值都归一到 0。
    fn position(&self) -> f32 {
        (-f32::from(self.handle.offset().y)).max(0.)
    }

    /// 可滚动范围；内容没有溢出时为 0。
    fn max(&self) -> f32 {
        f32::from(self.handle.max_offset().y).max(0.)
    }

    /// 是否已经贴到底部。
    fn at_end(&self) -> bool {
        self.max() - self.position() <= EDGE_SLACK
    }
}

/// 固定最大高度的内部滚动框；内容超出上限时滚动，并叠加边缘渐隐与滚动条。
pub(crate) fn capped_scroll(
    ctx: &Ctx,
    key: &str,
    max_height: f32,
    fade: f32,
    backdrop: Rgba,
    content: impl IntoElement + 'static,
) -> Div {
    let state = ctx.scroll_state(key);
    state.pin_to_latest();
    let handle = state.handle.clone();
    let wheel = state.clone();
    let dragged = state.clone();
    let measured = state.clone();
    div()
        .relative()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .w_full()
        .min_w(px(0.))
        .min_h(px(0.))
        .child(
            div()
                .id(SharedString::from(format!("answer-scroll:{key}")))
                .flex()
                .flex_col()
                .w_full()
                .min_w(px(0.))
                .min_h(px(0.))
                .max_h(px(max_height))
                .overflow_y_scroll()
                .track_scroll(&handle)
                // 内部还能滚就截断滚轮冒泡；贴到顶或底时把滚轮交还外层时间线。
                .on_scroll(move |event, window, cx| {
                    let delta =
                        event.delta.pixel_delta(window.line_height()).y.as_f32();
                    if wheel.on_wheel(delta) {
                        cx.stop_propagation();
                    }
                })
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_shrink_0()
                        .w_full()
                        .min_w(px(0.))
                        .child(content),
                ),
        )
        .child(
            edge_fade_when(backdrop, true, px(fade), {
                let handle = handle.clone();
                move || edge_visible(&handle, true)
            })
            .absolute()
            .top(px(0.))
            .left(px(0.)),
        )
        .child(
            edge_fade_when(backdrop, false, px(fade), {
                let handle = handle.clone();
                move || edge_visible(&handle, false)
            })
            .absolute()
            .bottom(px(0.))
            .left(px(0.)),
        )
        .child(scroll_bar(
            ctx.theme,
            SharedString::from(format!("answer-scrollbar:{key}")),
            state.bar(),
            move || measured.metrics(),
            move |event, window, _| {
                dragged.scroll_to_offset(event.offset());
                window.refresh();
            },
        ))
}

fn edge_visible(handle: &ScrollHandle, from_top: bool) -> bool {
    let floor = f32::from(handle.max_offset().y).max(0.0);
    if floor <= 0.5 {
        return false;
    }
    let top = (-f32::from(handle.offset().y)).max(0.0);
    if from_top {
        top > 1.0
    } else {
        top < floor - 1.0
    }
}
