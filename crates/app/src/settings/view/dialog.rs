// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 设置弹窗外壳：全窗遮罩、居中面板、左侧通道导航与统一页头。

use gpui::{AnyElement, App, ClickEvent, KeyDownEvent, Window, div, prelude::*, px};

use theme::Theme;
use ui::icons::Icon;

use super::search::{self, SearchField};
use super::sidebar::{self, Section};

/// 设置面板最大宽度与高度；比旧版更宽，容纳提供商的双栏编辑体验。
const PANEL_MAX_WIDTH: f32 = 1080.;
const PANEL_MAX_HEIGHT: f32 = 700.;

/// 渲染设置弹窗；`content` 为右侧分页或搜索结果区域。
pub fn render(
    theme: &Theme,
    active: Section,
    search: &SearchField<'_>,
    provider_count: usize,
    model_count: usize,
    content: AnyElement,
    on_select: impl Fn(Section, &mut Window, &mut App) + Clone + 'static,
    on_search_key: impl Fn(&KeyDownEvent, &mut Window, &mut App) + 'static,
    on_close: impl Fn(&ClickEvent, &mut Window, &mut App) + Clone + 'static,
) -> AnyElement {
    let close = div()
        .id("settings-dialog-close")
        .size(px(30.))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .rounded(theme.layout.menu_item_radius)
        .cursor_pointer()
        .hover(|style| style.bg(theme.colors.hover_bg))
        .on_click(on_close.clone())
        .child(Icon::XmarkSmall.view(14., theme.colors.text_secondary));

    let panel = div()
        .id("settings-dialog")
        .w_full()
        .max_w(px(PANEL_MAX_WIDTH))
        .h_full()
        .max_h(px(PANEL_MAX_HEIGHT))
        .flex()
        .flex_row()
        .overflow_hidden()
        .rounded(px(theme.layout.radius_dialog))
        .border_1()
        .border_color(theme.colors.border_base)
        .bg(theme.colors.main_bg)
        .shadow(theme.menu_shadow())
        .on_click(|_, _, cx| cx.stop_propagation())
        .child(sidebar::render(
            theme,
            active,
            provider_count,
            model_count,
            on_select,
        ))
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .min_h(px(0.))
                .h_full()
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .gap(px(16.))
                        .px(px(28.))
                        .py(px(20.))
                        .border_b_1()
                        .border_color(theme.colors.hairline)
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.))
                                .flex()
                                .flex_col()
                                .gap(px(4.))
                                .child(
                                    div()
                                        .text_size(px(24.))
                                        .line_height(px(32.))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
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
                        )
                        .child(
                            div()
                                .w(px(220.))
                                .flex_shrink_0()
                                .child(search::render_search_field(theme, search, on_search_key)),
                        )
                        .child(close),
                )
                .child(content),
        );

    div()
        .id("settings-dialog-backdrop")
        .absolute()
        .inset_0()
        .occlude()
        .flex()
        .items_center()
        .justify_center()
        .p(px(24.))
        .bg(theme.colors.scrim)
        .on_click(on_close)
        .child(panel)
        .into_any_element()
}
