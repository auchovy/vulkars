// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use gpui::{Div, Stateful, div, prelude::*, px};

use theme::Theme;

/// 标题栏侧边栏开关：28×28、圆角 8px、悬停叠加 `hover_bg`。
/// 图标取自 Electron 的 `layout-left-full`，静息色用次级图标色。
pub fn sidebar_toggle(theme: &Theme) -> Stateful<Div> {
    div()
        .id("sidebar-toggle")
        .size(px(28.))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(8.))
        .hover(|style| style.bg(theme.colors.hover_bg))
        .child(crate::icons::Icon::LayoutLeftFull.view(16., theme.colors.text_muted))
}
