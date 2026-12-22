// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 回答页树形分支引导线：对应 answer.css 的 `.answer-tree`。
//!
//! 每个直接子项用整项大小的 canvas 直接画一条指向图标的肘线，以及一段树轨：
//! 第一条之前不画，最后一条之后不画。线条位置按整项边界计算，不依赖 0.5px
//! 的布局元素，避免设备像素取整把线抹掉。

use gpui::{
    AnyElement, Bounds, Div, PathBuilder, Pixels, Rgba, Window, canvas, div, point, prelude::*, px,
};

const TREE_GAP: f32 = 4.0;
/// 肘线中心的纵向位置：`top: 11.5px` 的 0.5px 线，中心在 11.75。
const ELBOW_CENTER: f32 = 11.75;
/// 竖轨顶部与下一项中线的纵向位置。
const RAIL_TOP: f32 = 12.0;

/// 包一层树容器：每个子项左侧按 `indent` 缩进，并由子项外的 canvas 绘制树线。
pub(crate) fn tree(children: Vec<AnyElement>, indent: f32, color: Rgba) -> Div {
    let count = children.len();
    let items = children
        .into_iter()
        .enumerate()
        .map(|(index, child)| branch(indent, color, index == 0, index + 1 == count, child));
    div()
        .flex()
        .flex_col()
        .w_full()
        .min_w(px(0.))
        .children(items)
}

fn branch(indent: f32, color: Rgba, is_first: bool, is_last: bool, child: AnyElement) -> Div {
    let mut root = div().relative().flex().flex_col().w_full().min_w(px(0.));
    if !is_last {
        // 把项间空隙算进自身高度，竖轨就能在本项 canvas 内一直画到下一项顶部。
        root = root.pb(px(TREE_GAP));
    }
    root.child(
        div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .w_full()
            .min_w(px(0.))
            .pl(px(indent))
            .child(child),
    )
    .child(
        canvas(
            |_, _, _| {},
            move |bounds, _, window, _| {
                paint_branch(window, bounds, indent, is_first, is_last, color)
            },
        )
        .absolute()
        .top(px(0.))
        .left(px(0.))
        .size_full(),
    )
}

fn paint_branch(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    indent: f32,
    is_first: bool,
    is_last: bool,
    color: Rgba,
) {
    // CSS 的线条以 0.5px 边框占据一个像素带；路径描边以中心定位，补 0.25 对齐。
    let rail_x = indent / 2.0 + 0.25;
    let origin_x = bounds.origin.x.as_f32();
    let origin_y = bounds.origin.y.as_f32();
    let rail_start = if is_first { RAIL_TOP } else { 0.0 };
    let rail_end = if is_last {
        RAIL_TOP
    } else {
        bounds.size.height.as_f32()
    };
    if rail_end > rail_start {
        stroke_line(
            window,
            (origin_x + rail_x, origin_y + rail_start),
            (origin_x + rail_x, origin_y + rail_end),
            color,
        );
    }
    let elbow_end = (indent - 3.0).max(rail_x);
    stroke_line(
        window,
        (origin_x + rail_x, origin_y + ELBOW_CENTER),
        (origin_x + elbow_end, origin_y + ELBOW_CENTER),
        color,
    );
}

fn stroke_line(window: &mut Window, from: (f32, f32), to: (f32, f32), color: Rgba) {
    let mut builder = PathBuilder::stroke(px(0.5));
    builder.move_to(point(px(from.0), px(from.1)));
    builder.line_to(point(px(to.0), px(to.1)));
    if let Ok(path) = builder.build() {
        window.paint_path(path, color);
    }
}
