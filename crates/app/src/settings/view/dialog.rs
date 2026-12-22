// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 设置弹窗外壳：全窗遮罩、居中面板与左侧导航。

use gpui::{AnyElement, App, ClickEvent, FontWeight, KeyDownEvent, Window, div, prelude::*, px};

use theme::Theme;
use ui::widgets;

use super::search::SearchField;
use super::sidebar::{self, Section};

/// 渲染设置弹窗；`content` 为右侧分页或搜索结果区域。
pub fn render(
    theme: &Theme,
    active: Section,
    search: &SearchField<'_>,
    content: AnyElement,
    on_select: impl Fn(Section, &mut Window, &mut App) + Clone + 'static,
    on_search_key: impl Fn(&KeyDownEvent, &mut Window, &mut App) + 'static,
    on_close: impl Fn(&ClickEvent, &mut Window, &mut App) + Clone + 'static,
) -> AnyElement {
    let page_header = div().w_full().flex().justify_center().child(
        div()
            .w_full()
            .max_w(theme.layout.conversation_max_width)
            .px(px(32.))
            .pt(px(32.))
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(
                div()
                    .text_size(px(24.))
                    .line_height(px(32.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.colors.text_base)
                    .child(active.label()),
            )
            .child(
                div()
                    .text_size(px(13.))
                    .line_height(px(20.))
                    .text_color(theme.colors.text_secondary)
                    .child(active.description()),
            ),
    );

    let panel = widgets::dialog(theme, "settings-dialog")
        .w_full()
        .max_w(px(980.))
        .h_full()
        .max_h(px(640.))
        .flex_row()
        .rounded(theme.layout.radius_dialog)
        .bg(theme.colors.main_bg)
        .child(sidebar::render(
            theme,
            active,
            search,
            on_select,
            on_search_key,
            on_close.clone(),
        ))
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .min_h(px(0.))
                .h_full()
                .flex()
                .flex_col()
                .child(page_header)
                .child(content),
        );

    widgets::overlay(theme, "settings-dialog-backdrop")
        .p(px(16.))
        .on_click(on_close)
        .child(panel)
        .into_any_element()
}
