// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 设置弹窗：全窗遮罩、居中面板、搜索栏与关闭按钮。

use gpui::{AnyElement, App, ClickEvent, KeyDownEvent, Window, div, prelude::*, px};

use ui::icons::Icon;
use theme::Theme;

use super::search::{self, SearchField};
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
    let close = div()
        .id("settings-dialog-close")
        .size(px(28.))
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
        .max_w(px(1040.))
        .h_full()
        .max_h(px(680.))
        .flex()
        .flex_row()
        .overflow_hidden()
        .rounded(theme.layout.radius_dialog)
        .border_1()
        .border_color(theme.colors.border_base)
        .bg(theme.colors.main_bg)
        .shadow(theme.menu_shadow())
        .on_click(|_, _, cx| cx.stop_propagation())
        .child(sidebar::render(theme, active, on_select))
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
                        .gap(px(8.))
                        .px(px(24.))
                        .py(px(12.))
                        .border_b_1()
                        .border_color(theme.colors.hairline)
                        .bg(theme.colors.titlebar_bg)
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.))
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
        .flex()
        .items_center()
        .justify_center()
        .p(px(24.))
        .bg(theme.colors.scrim)
        .on_click(on_close)
        .child(panel)
        .into_any_element()
}
