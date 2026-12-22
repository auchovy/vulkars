// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use gpui::{Div, div, prelude::*, px};

use theme::Theme;

/// 浮起表面：弹出层与对话框共用的材质。
/// 圆角 --radius-popover (12px)；底色用 menu_bg 作为 --v2-material-surface-strong
/// 的不透明近似；1px 描边 border-base；投影取 menu_shadow()（--v2-elevation-floating）。
/// 来源 popover.css [data-component="popover-content"] 与 dialog.css [data-slot="dialog-container"]。
pub fn surface(theme: &Theme) -> Div {
    div()
        .rounded(px(12.))
        .bg(theme.colors.menu_bg)
        .border(px(1.))
        .border_color(theme.colors.border_base)
        .shadow(theme.menu_shadow())
}
