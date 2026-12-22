// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use gpui::{
    App, ClickEvent, CursorStyle, Div, ElementId, FontWeight, SharedString, Stateful, Window, div,
    prelude::*, px,
};

use theme::{Theme, ui_rem};

/// 按钮视觉变体，对应 button.css 的 `data-variant`。
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ButtonVariant {
    /// 主按钮：--v2-background-bg-contrast（深色覆盖为纸面反色）
    Primary,
    /// 次级按钮：纸面底（neutral）
    Secondary,
    /// 幽灵按钮：透明底
    Ghost,
    /// 危险按钮：纸面底 + --v2-state-fg-danger
    Danger,
}

/// 通用按钮：normal 尺寸（高 30px、左右内边距 12px、圆角 8px、字号 12px、
/// 行高 20px、内间距 6px），来源 button.css [data-component="button-v2"]。
/// `disabled` 时按 CSS 取 0.4 / 0.5 透明度并隐藏悬停效果。
pub fn button(
    theme: &Theme,
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    variant: ButtonVariant,
    disabled: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let colors = theme.colors;
    let label: SharedString = label.into();
    let (bg, fg, hover_bg, border) = match variant {
        ButtonVariant::Primary => (
            Some(colors.contrast_bg),
            colors.contrast_fg,
            colors.contrast_hover_bg,
            None,
        ),
        ButtonVariant::Secondary => (
            Some(colors.neutral_bg),
            colors.neutral_fg,
            colors.neutral_hover_bg,
            Some(colors.border_muted),
        ),
        ButtonVariant::Ghost => (None, colors.text_base, colors.overlay_hover, None),
        ButtonVariant::Danger => (
            Some(colors.paper_bg),
            colors.danger,
            colors.paper_hover_bg,
            Some(colors.border_muted),
        ),
    };

    let base = div()
        .id(id)
        .h(px(30.))
        .px(px(12.))
        .flex()
        .items_center()
        .justify_center()
        .gap(px(6.))
        .rounded(px(8.))
        .text_size(ui_rem(12.))
        .line_height(ui_rem(20.))
        .font_weight(FontWeight::NORMAL)
        .text_color(fg)
        .when_some(bg, |el, color| el.bg(color))
        .when_some(border, |el, color| {
            // CSS 用 inset hairline 描边 --v2-border-border-muted。
            el.border(px(1.)).border_color(color)
        })
        .child(label);

    if disabled {
        let opacity = match variant {
            ButtonVariant::Primary => 0.4,
            _ => 0.5,
        };
        base.opacity(opacity)
            .cursor(CursorStyle::OperationNotAllowed)
    } else {
        base.cursor_pointer()
            .hover(move |style| style.bg(hover_bg))
            .on_click(on_click)
    }
}
