// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 会话上下文视图：在「上下文」标签下展示当前会话的模型、用量与统计摘要。

use gpui::{Div, FontWeight, div, prelude::*, px};

use theme::{Theme, ui_rem};
use ui::widgets;

/// 上下文摘要的借用视图；所有字段由调用方从会话模型投影。
pub struct ContextView<'a> {
    pub title: &'a str,
    pub status_label: &'a str,
    pub status_variant: widgets::BadgeVariant,
    pub model: Option<&'a str>,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub message_count: usize,
    pub tool_count: usize,
}

/// 渲染上下文视图：可滚动内容区，顶部标题与状态，下方用量统计卡片。
pub fn render(theme: &Theme, view: &ContextView<'_>) -> Div {
    let stats = [
        ("输入 tokens", view.input_tokens.to_string()),
        ("输出 tokens", view.output_tokens.to_string()),
        ("消息", view.message_count.to_string()),
        ("工具调用", view.tool_count.to_string()),
    ];
    crate::shell::page::panel()
        // Windows 的视图标签位于面板头部内，非 Windows 需让出下溢的会话标题栏。
        .when(!cfg!(target_os = "windows"), |el| {
            el.pt(theme.layout.session_titlebar_overhang())
        })
        .child(
            div()
                .id("session-context-scroll")
                .flex_1()
                .min_h(px(0.))
                .w_full()
                .overflow_y_scroll()
                .child(
                    div().w_full().flex().justify_center().child(
                        div()
                            .w_full()
                            .max_w(theme.layout.session_max_width)
                            .px(px(16.))
                            .py(px(24.))
                            .flex()
                            .flex_col()
                            .gap(px(16.))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.))
                                    .child(
                                        div()
                                            .min_w(px(0.))
                                            .overflow_hidden()
                                            .whitespace_nowrap()
                                            .text_ellipsis()
                                            .text_size(ui_rem(16.))
                                            .line_height(ui_rem(22.))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(theme.colors.text_main)
                                            .child(view.title.to_owned()),
                                    )
                                    .child(widgets::badge(
                                        theme,
                                        view.status_label,
                                        view.status_variant,
                                    )),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(4.))
                                    .child(
                                        div()
                                            .text_size(ui_rem(12.))
                                            .line_height(ui_rem(18.))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(theme.colors.text_secondary)
                                            .child("当前模型"),
                                    )
                                    .child(
                                        div()
                                            .text_size(ui_rem(13.))
                                            .line_height(ui_rem(20.))
                                            .text_color(if view.model.is_some() {
                                                theme.colors.text_base
                                            } else {
                                                theme.colors.text_muted
                                            })
                                            .child(view.model.unwrap_or("未选择模型").to_owned()),
                                    ),
                            )
                            .child(
                                div().flex().flex_wrap().gap(px(12.)).children(
                                    stats
                                        .into_iter()
                                        .map(|(label, value)| widgets::stat(theme, label, value)),
                                ),
                            ),
                    ),
                ),
        )
}
