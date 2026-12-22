// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 回答页内部固定高度滚动框：最大高度限制与可滚动边缘渐隐。

use gpui::{Div, Rgba, ScrollHandle, SharedString, div, prelude::*, px};
use ui::widgets::edge_fade_when;

use super::Ctx;

/// 固定最大高度的内部滚动框；内容超出上限时滚动，并在仍有内容的方向叠加渐隐。
pub(crate) fn capped_scroll(
    ctx: &Ctx,
    key: &str,
    max_height: f32,
    fade: f32,
    backdrop: Rgba,
    content: impl IntoElement + 'static,
) -> Div {
    let handle = ctx.scroll_handle(key);
    let scroll_lock = handle.clone();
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
                // 内部滚动框能滚动时截断滚轮冒泡，避免同时带动外层时间线。
                .on_scroll(move |_, _, cx| {
                    if scroll_lock.max_offset().y > px(0.5) {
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
