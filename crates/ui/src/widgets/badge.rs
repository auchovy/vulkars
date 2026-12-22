// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use gpui::{Div, FontWeight, SharedString, div, prelude::*, px};

use theme::{Theme, ui_rem};

/// 徽章外观，对应 badge.css 的 `data-variant`。
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BadgeVariant {
    /// 默认中性：layer-02 底 + border-base 描边
    Neutral,
    /// 强调色：--v2-background-bg-accent 底 + 反色文字
    Accent,
    /// 弱化：layer-03 底、无描边
    Subtle,
}

/// 徽章：高 16px、左右内边距 4px、圆角 --radius-xs (4px)、字号 12px、
/// 字重 medium、元素间距 4px。来源 badge.css [data-component="tag"]。
pub fn badge(theme: &Theme, label: impl Into<SharedString>, variant: BadgeVariant) -> Div {
    let colors = theme.colors;
    let label: SharedString = label.into();
    let (bg, fg, border) = match variant {
        BadgeVariant::Neutral => (
            colors.raised_bg,
            colors.text_secondary,
            Some(colors.border_base),
        ),
        BadgeVariant::Accent => (colors.accent_bg, colors.on_accent, None),
        BadgeVariant::Subtle => (colors.active_bg, colors.text_secondary, None),
    };

    div()
        .h(px(16.))
        .px(px(4.))
        .flex()
        .items_center()
        .justify_center()
        .gap(px(4.))
        .rounded(px(4.))
        .bg(bg)
        .when_some(border, |el, color| el.border(px(1.)).border_color(color))
        .text_size(ui_rem(12.))
        // CSS line-height: 1；这里用 16px 避免固定高度内裁切字形。
        .line_height(ui_rem(16.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(fg)
        .child(label)
}
