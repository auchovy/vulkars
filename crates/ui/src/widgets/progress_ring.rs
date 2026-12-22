// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 圆形进度环：用描边路径绘制轨道与 0–100% 的进度弧。

use std::f32::consts::{PI, TAU};

use gpui::{
    Bounds, IntoElement, PathBuilder, Pixels, Rgba, Styled, Window, canvas, point, px,
};

const STROKE_WIDTH: f32 = 1.5;
/// 每段圆弧的步进角度，足够小以保证 14px 圆环视觉平滑。
const ARC_STEP: f32 = 0.10;

/// 绘制直径 `diameter` 的圆形进度环；`percent` 超过 100 时按满环处理。
pub fn progress_ring(
    diameter: f32,
    percent: u32,
    track: Rgba,
    fill: Rgba,
) -> impl IntoElement + Styled {
    let percent = percent.min(100);
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| paint_ring(window, bounds, percent, track, fill),
    )
    .size(px(diameter))
    .flex_shrink_0()
}

fn paint_ring(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    percent: u32,
    track: Rgba,
    fill: Rgba,
) {
    let center_x = bounds.origin.x.as_f32() + bounds.size.width.as_f32() / 2.0;
    let center_y = bounds.origin.y.as_f32() + bounds.size.height.as_f32() / 2.0;
    let radius = ((bounds.size.width.as_f32().min(bounds.size.height.as_f32())) - STROKE_WIDTH) / 2.0;
    if radius <= 0.0 {
        return;
    }
    // 从 12 点方向顺时针绘制。
    paint_arc(
        window,
        center_x,
        center_y,
        radius,
        -PI / 2.0,
        TAU,
        track,
    );
    if percent > 0 {
        let sweep = TAU * percent as f32 / 100.0;
        paint_arc(window, center_x, center_y, radius, -PI / 2.0, sweep, fill);
    }
}

fn paint_arc(
    window: &mut Window,
    center_x: f32,
    center_y: f32,
    radius: f32,
    start: f32,
    sweep: f32,
    color: Rgba,
) {
    let steps = ((sweep / ARC_STEP).ceil() as usize).max(2);
    let mut builder = PathBuilder::stroke(px(STROKE_WIDTH));
    for index in 0..=steps {
        let angle = start + sweep * index as f32 / steps as f32;
        let x = center_x + radius * angle.cos();
        let y = center_y + radius * angle.sin();
        if index == 0 {
            builder.move_to(point(px(x), px(y)));
        } else {
            builder.line_to(point(px(x), px(y)));
        }
    }
    if let Ok(path) = builder.build() {
        window.paint_path(path, color);
    }
}
