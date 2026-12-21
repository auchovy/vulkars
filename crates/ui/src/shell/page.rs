// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 工作区统一页面面板，对应 Electron `packages/app/src/shell/page.tsx`
//! 的 `PagePanel`。
//!
//! 面板只负责布局，不绘制背景也不自带文字色：画布由外壳的统一工作区
//! 容器承担，各工作区页面都挂载在这同一块面板内，不会盖住 Windows 主区
//! 左上圆角。

use gpui::{Div, div, prelude::*, px};

/// 创建统一工作区页面面板：填满主区、纵向排列、可收缩并裁剪溢出内容。
pub fn panel() -> Div {
    div()
        .size_full()
        .flex()
        .flex_col()
        .min_h(px(0.))
        .overflow_hidden()
}
