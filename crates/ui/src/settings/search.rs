// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 设置弹窗的搜索框、搜索结果列表与内容滚动区。

use gpui::{
    AnyElement, App, ClickEvent, Div, FocusHandle, FontWeight, KeyDownEvent, SharedString,
    Stateful, Window, div, prelude::*, px, relative,
};

use crate::theme::Theme;

/// 搜索框的只读视图。
pub struct SearchField<'a> {
    pub id: &'static str,
    pub query: &'a str,
    pub placeholder: &'a str,
    pub focus: &'a FocusHandle,
}

/// 渲染搜索输入框；点击时聚焦，按键交给调用方处理。
pub fn render_search_field(
    theme: &Theme,
    view: &SearchField<'_>,
    on_key: impl Fn(&KeyDownEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let focus_for_click = view.focus.clone();
    let text = if view.query.is_empty() {
        view.placeholder.to_owned()
    } else {
        view.query.to_owned()
    };

    div()
        .id(view.id)
        .h(theme.layout.sidebar_search_height)
        .w_full()
        .flex()
        .items_center()
        .px(px(10.))
        .rounded(theme.layout.menu_item_radius)
        .border_1()
        .border_color(theme.colors.hairline)
        .bg(theme.colors.raised_bg)
        .text_size(px(13.))
        .text_color(if view.query.is_empty() {
            theme.colors.text_muted
        } else {
            theme.colors.text_base
        })
        .track_focus(view.focus)
        .on_key_down(on_key)
        .on_click(move |_, window, cx| {
            window.focus(&focus_for_click, cx);
        })
        .child(text)
}

/// 搜索结果行的只读视图。
pub struct SearchResultView<'a> {
    pub id: &'a str,
    pub title: &'a str,
    pub description: &'a str,
    pub page_name: &'a str,
    pub owner: &'a str,
}

/// 渲染一条搜索结果；点击后由调用方跳转。
pub fn render_result_row(
    theme: &Theme,
    item: &SearchResultView<'_>,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let id: SharedString = format!("settings-result-{}", item.id).into();
    let description = item.description.to_owned();
    let meta = if item.owner.is_empty() {
        item.page_name.to_owned()
    } else {
        format!("{} · {}", item.page_name, item.owner)
    };

    div()
        .id(id)
        .w_full()
        .px(px(12.))
        .py(px(10.))
        .flex()
        .flex_col()
        .gap_1()
        .rounded(theme.layout.menu_item_radius)
        .border_1()
        .border_color(theme.colors.hairline)
        .bg(theme.colors.raised_bg)
        .cursor_pointer()
        .hover(|style| style.bg(theme.colors.hover_bg))
        .on_click(on_click)
        .child(
            div()
                .text_size(px(13.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.colors.text_base)
                .child(item.title.to_owned()),
        )
        .when(!description.is_empty(), |el| {
            el.child(
                div()
                    .text_size(px(12.))
                    .line_height(relative(1.5))
                    .text_color(theme.colors.text_muted)
                    .child(description),
            )
        })
        .child(
            div()
                .text_size(px(11.))
                .text_color(theme.colors.text_secondary)
                .child(meta),
        )
}

/// 搜索结果的分组标题。
pub fn render_group_label(theme: &Theme, label: &str) -> Div {
    div()
        .text_size(px(12.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme.colors.text_secondary)
        .child(label.to_owned())
}

/// 搜索结果滚动区域。
pub fn render_results_scroll(theme: &Theme, children: Vec<AnyElement>) -> Stateful<Div> {
    div()
        .id("settings-search-results")
        .flex_1()
        .min_h(px(0.))
        .overflow_y_scroll()
        .child(
            div().w_full().flex().justify_center().child(
                div()
                    .w_full()
                    .max_w(theme.layout.conversation_max_width)
                    .px(px(24.))
                    .py(px(24.))
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .children(children),
            ),
        )
}

/// 分页内容滚动区域。
pub fn render_content_scroll(theme: &Theme, content: impl IntoElement) -> Stateful<Div> {
    div()
        .id("settings-page-scroll")
        .flex_1()
        .min_h(px(0.))
        .overflow_y_scroll()
        .child(
            div().w_full().flex().justify_center().child(
                div()
                    .w_full()
                    .max_w(theme.layout.conversation_max_width)
                    .px(px(24.))
                    .py(px(24.))
                    .child(content),
            ),
        )
}
