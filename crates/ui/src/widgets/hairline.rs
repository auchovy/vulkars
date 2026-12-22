// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 亚像素细分隔线：用路径绘制 0.5px 线，避免布局取整与 quad 栅格化把线抹掉。

use gpui::{Bounds, IntoElement, PathBuilder, Pixels, Rgba, Window, canvas, point, prelude::*, px};

/// 水平 0.5px 细分隔线，宽度跟随父容器。
pub fn hairline(color: Rgba) -> impl IntoElement + Styled {
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| paint_horizontal(window, bounds, color),
    )
    .w_full()
    .h(px(0.5))
    .flex_shrink_0()
}

/// 垂直 0.5px 细分隔线，高度跟随父容器。
pub fn vertical_hairline(color: Rgba) -> impl IntoElement + Styled {
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| paint_vertical(window, bounds, color),
    )
    .h_full()
    .w(px(0.5))
    .flex_shrink_0()
}

fn paint_horizontal(window: &mut Window, bounds: Bounds<Pixels>, color: Rgba) {
    let y = bounds.origin.y + bounds.size.height * 0.5;
    let mut builder = PathBuilder::stroke(px(0.5));
    builder.move_to(point(bounds.origin.x, y));
    builder.line_to(point(bounds.origin.x + bounds.size.width, y));
    if let Ok(path) = builder.build() {
        window.paint_path(path, color);
    }
}

fn paint_vertical(window: &mut Window, bounds: Bounds<Pixels>, color: Rgba) {
    let x = bounds.origin.x + bounds.size.width * 0.5;
    let mut builder = PathBuilder::stroke(px(0.5));
    builder.move_to(point(x, bounds.origin.y));
    builder.line_to(point(x, bounds.origin.y + bounds.size.height));
    if let Ok(path) = builder.build() {
        window.paint_path(path, color);
    }
}
