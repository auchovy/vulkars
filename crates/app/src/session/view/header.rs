// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 会话头视觉组件：标题、状态徽章与 token 用量。
//!
//! 视图数据由调用方投影；文案与状态判定留在 app 层。

use gpui::{AnyElement, FontWeight, div, prelude::*, px};

use theme::Theme;
use ui::widgets::{self, BadgeVariant};

/// 会话头整体视图。
pub struct HeaderView<'a> {
    pub title: &'a str,
    pub status_label: &'a str,
    pub status_variant: BadgeVariant,
    pub usage: Option<HeaderUsageView>,
    pub reverted: bool,
}

/// token 用量显示数据；为零时调用方传 `None`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HeaderUsageView {
    pub input_tokens: u64,
    pub output_tokens: u64,
}

/// 渲染会话头；没有会话信息时仍展示“新会话”占位。
pub fn render(theme: &Theme, view: &HeaderView<'_>) -> AnyElement {
    let left = div()
        .flex()
        .items_center()
        .gap(px(8.))
        .min_w(px(0.))
        .child(
            div()
                .text_size(px(15.))
                .line_height(px(22.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.colors.text_base)
                .child(view.title.to_owned()),
        )
        .child(widgets::badge(
            theme,
            view.status_label,
            view.status_variant,
        ))
        .when_some(view.usage, |el, usage| {
            el.child(widgets::badge(
                theme,
                format!("输入 {} · 输出 {}", usage.input_tokens, usage.output_tokens),
                BadgeVariant::Subtle,
            ))
        })
        .when(view.reverted, |el| {
            el.child(widgets::badge(theme, "已回退", BadgeVariant::Neutral))
        });

    div()
        .flex()
        .items_center()
        .gap(px(12.))
        .w_full()
        .h(theme.layout.titlebar_height)
        .px(px(24.))
        .bg(theme.colors.main_bg)
        .child(left)
        .into_any_element()
}
