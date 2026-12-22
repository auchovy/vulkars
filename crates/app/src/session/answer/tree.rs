// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 回答页树形分支引导线：对应 answer.css 的 `.answer-tree`。
//!
//! 每个直接子项画一条指向图标的肘线，以及一段延伸到下一项中线的竖轨；
//! 最后一项不画竖轨，上一项的竖轨停在它中线，不会越过展开的正文。

use gpui::{AnyElement, Div, Rgba, div, prelude::*, px};
use ui::widgets::{hairline, vertical_hairline};

const TREE_GAP: f32 = 4.0;
const ELBOW_TOP: f32 = 11.5;
const RAIL_TOP: f32 = 12.0;

/// 包一层缩进的树容器：子项之间间隔 4px，左侧按 `indent` 缩进。
pub(crate) fn tree(children: Vec<AnyElement>, indent: f32, color: Rgba) -> Div {
    let last = children.len().saturating_sub(1);
    let items = children
        .into_iter()
        .enumerate()
        .map(|(index, child)| branch(indent, color, index == last, child));
    div()
        .relative()
        .flex()
        .flex_col()
        .gap(px(TREE_GAP))
        .pl(px(indent))
        .min_w(px(0.))
        .children(items)
}

fn branch(indent: f32, color: Rgba, is_last: bool, child: AnyElement) -> Div {
    let half = indent / 2.0;
    let mut item = div().relative().child(child).child(
        hairline(color)
            .absolute()
            .left(px(-half))
            .top(px(ELBOW_TOP))
            .w(px(half - 3.0)),
    );
    if !is_last {
        item = item.child(
            div()
                .absolute()
                .left(px(-half))
                .top(px(RAIL_TOP))
                .bottom(px(-(TREE_GAP + RAIL_TOP)))
                .w(px(0.5))
                .child(vertical_hairline(color)),
        );
    }
    item
}
