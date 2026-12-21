// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 侧面板上下文卡片视觉。

use gpui::{Div, FontWeight, div, prelude::*, px};

use crate::theme::Theme;

/// 上下文摘要的借用视图。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct ContextCardView<'a> {
    pub model: Option<&'a str>,
    pub usage: Option<&'a str>,
    pub notes: &'a [String],
}

pub(super) fn render_context(theme: &Theme, summary: Option<&ContextCardView<'_>>) -> Div {
    let Some(summary) = summary else {
        return super::empty_hint(theme, "当前会话还没有上下文摘要。");
    };
    let mut card = div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .rounded(theme.layout.radius_card)
        .border_1()
        .border_color(theme.colors.border_muted)
        .bg(theme.colors.titlebar_bg)
        .p(px(12.));
    if let Some(model) = summary.model {
        card = card.child(
            div()
                .text_size(px(12.))
                .line_height(px(18.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.colors.text_base)
                .child(model.to_owned()),
        );
    }
    if let Some(usage) = summary.usage {
        card = card.child(
            div()
                .text_size(px(12.))
                .line_height(px(18.))
                .text_color(theme.colors.text_muted)
                .child(usage.to_owned()),
        );
    }
    card.children(summary.notes.iter().map(|note| {
        div()
            .text_size(px(12.))
            .line_height(px(18.))
            .text_color(theme.colors.text_secondary)
            .child(note.as_str().to_owned())
    }))
}
