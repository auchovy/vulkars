// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 设置弹窗外壳：全窗遮罩、居中面板、顶部标题栏与左侧导航。

use gpui::{AnyElement, App, ClickEvent, FontWeight, KeyDownEvent, Window, div, prelude::*, px};

use theme::{Theme, ui_rem};
use ui::icons::Icon;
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
    on_search_key: impl Fn(&KeyDownEvent, &mut Window, &mut App) -> bool + 'static,
    on_close: impl Fn(&ClickEvent, &mut Window, &mut App) + Clone + 'static,
) -> AnyElement {
    let title = div()
        .flex_shrink_0()
        .h(px(48.))
        .px(px(20.))
        .flex()
        .items_center()
        .child(
            div()
                .text_size(ui_rem(13.))
                .line_height(ui_rem(20.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.colors.text_base)
                .child("设置"),
        );

    let close = div()
        .flex_shrink_0()
        .h(px(48.))
        .px(px(20.))
        .flex()
        .items_center()
        .justify_end()
        .child(
            div()
                .id("settings-close")
                .size(px(28.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(theme.layout.menu_item_radius)
                .cursor_pointer()
                .hover(|style| style.bg(theme.colors.hover_bg))
                .on_click(on_close.clone())
                .child(Icon::XmarkSmall.view(14., theme.colors.text_secondary)),
        );

    // 相对原 800x780 等比放大 1.2 倍；窗口高度不足时由可用空间收敛。
    let panel = widgets::dialog(theme, "settings-dialog")
        .w_full()
        .max_w(px(960.))
        .h_full()
        .max_h(px(936.))
        .flex_row()
        .rounded(theme.layout.radius_dialog)
        .bg(theme.colors.main_bg)
        .child(
            div()
                .w(px(sidebar::RAIL_WIDTH))
                .h_full()
                .flex_shrink_0()
                .flex()
                .flex_col()
                .rounded_l(theme.layout.radius_dialog)
                .bg(theme.colors.sidebar_bg)
                .child(title)
                .child(
                    div()
                        .flex_1()
                        .min_h(px(0.))
                        .flex()
                        .child(sidebar::render(
                            theme,
                            active,
                            search,
                            on_select,
                            on_search_key,
                        )),
                ),
        )
        .child(widgets::vertical_hairline(theme.colors.divider))
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .min_h(px(0.))
                .h_full()
                .flex()
                .flex_col()
                .child(close)
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .min_h(px(0.))
                        .flex()
                        .flex_col()
                        .child(content),
                ),
        );

    widgets::overlay(theme, "settings-dialog-backdrop")
        .p(px(8.))
        .on_click(on_close)
        .child(panel)
        .into_any_element()
}
