// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 回答页内部固定高度滚动框：最大高度限制与可滚动边缘渐隐。

use gpui::{
    Div, Hsla, Rgba, ScrollHandle, SharedString, canvas, div, fill, linear_color_stop,
    linear_gradient, prelude::*, px,
};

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
            edge_fade(&handle, fade, backdrop, true)
                .absolute()
                .top(px(0.))
                .left(px(0.))
                .w_full(),
        )
        .child(
            edge_fade(&handle, fade, backdrop, false)
                .absolute()
                .bottom(px(0.))
                .left(px(0.))
                .w_full(),
        )
}

fn edge_fade(
    handle: &ScrollHandle,
    fade: f32,
    backdrop: Rgba,
    from_top: bool,
) -> impl IntoElement + Styled {
    let handle = handle.clone();
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            if !edge_visible(&handle, from_top) {
                return;
            }
            let solid = Hsla::from(backdrop);
            let clear = solid.opacity(0.0);
            let background = if from_top {
                linear_gradient(
                    180.0,
                    linear_color_stop(solid, 0.0),
                    linear_color_stop(clear, 1.0),
                )
            } else {
                linear_gradient(
                    180.0,
                    linear_color_stop(clear, 0.0),
                    linear_color_stop(solid, 1.0),
                )
            };
            window.paint_quad(fill(bounds, background));
        },
    )
    .h(px(fade))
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
