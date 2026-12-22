// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 可滚动区域边缘渐隐：用背景色到透明的渐变把内容柔和地裁入背景。

use gpui::{
    Bounds, Hsla, IntoElement, Pixels, Rgba, Window, canvas, fill, linear_color_stop,
    linear_gradient, prelude::*,
};

/// 纵向边缘渐隐：`from_top` 为真时顶部为不透明背景色、向下渐隐；
/// 否则底部为不透明背景色、向上渐隐。
pub fn edge_fade(backdrop: Rgba, from_top: bool, height: Pixels) -> impl IntoElement + Styled {
    edge_fade_when(backdrop, from_top, height, || true)
}

/// 与 [`edge_fade`] 相同，但只在 `visible` 返回真时绘制，供随滚动状态变化显示。
pub fn edge_fade_when(
    backdrop: Rgba,
    from_top: bool,
    height: Pixels,
    visible: impl Fn() -> bool + 'static,
) -> impl IntoElement + Styled {
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            if visible() {
                paint(window, bounds, backdrop, from_top);
            }
        },
    )
    .w_full()
    .h(height)
    .flex_shrink_0()
}

fn paint(window: &mut Window, bounds: Bounds<Pixels>, backdrop: Rgba, from_top: bool) {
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
}
