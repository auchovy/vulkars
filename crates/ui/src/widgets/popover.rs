// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use gpui::{Div, ElementId, Stateful, prelude::*, px};

use theme::Theme;

use super::surface::floating;

/// 弹出层表面：在 floating 基础上按 popover.css 约束 200–320px 宽度，
/// 内边距 12px、纵向间距 8px（popover.css body padding 与 header gap）。
pub fn popover(theme: &Theme, id: impl Into<ElementId>) -> Stateful<Div> {
    floating(theme, id)
        .min_w(px(200.))
        .max_w(px(320.))
        .p(px(12.))
        .flex()
        .flex_col()
        .gap(px(8.))
}
