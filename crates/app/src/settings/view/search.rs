// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 设置弹窗的搜索框、搜索结果列表与内容滚动区。

use gpui::{
    AnyElement, App, ClickEvent, Div, Entity, FocusHandle, FontWeight, KeyDownEvent, SharedString,
    Stateful, Window, div, prelude::*, px, relative,
};

use theme::{Theme, ui_rem};
use ui::widgets::{TextInputState, TextInputView, search_text_input};

use crate::settings::Screen;

/// 搜索框的只读视图。
pub struct SearchField<'a> {
    pub id: &'static str,
    pub query: &'a str,
    pub placeholder: &'a str,
    pub focus: &'a FocusHandle,
    pub state: &'a TextInputState,
    pub entity: Entity<Screen>,
}

/// 渲染搜索输入框；点击时聚焦，按键交给调用方处理。
pub fn render_search_field(
    theme: &Theme,
    view: &SearchField<'_>,
    on_key: impl Fn(&KeyDownEvent, &mut Window, &mut App) -> bool + 'static,
) -> Stateful<Div> {
    search_text_input(
        theme,
        &TextInputView {
            id: view.id,
            value: view.query,
            placeholder: view.placeholder,
            focus: view.focus,
            masked: false,
            invalid: false,
            state: view.state,
        },
        view.entity.clone(),
        on_key,
    )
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
        .px(px(16.))
        .py(px(12.))
        .flex()
        .flex_col()
        .gap(px(2.))
        .rounded(theme.layout.radius_card)
        .border_1()
        .border_color(theme.colors.hairline)
        .bg(theme.colors.raised_bg)
        .cursor_pointer()
        .hover(|style| style.bg(theme.colors.hover_bg))
        .on_click(on_click)
        .child(
            div()
                .text_size(ui_rem(13.))
                .line_height(ui_rem(20.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.colors.text_base)
                .child(item.title.to_owned()),
        )
        .when(!description.is_empty(), |el| {
            el.child(
                div()
                    .text_size(ui_rem(12.))
                    .line_height(relative(1.5))
                    .text_color(theme.colors.text_secondary)
                    .child(description),
            )
        })
        .child(
            div()
                .text_size(ui_rem(11.))
                .text_color(theme.colors.text_muted)
                .child(meta),
        )
}

/// 搜索结果的分组标题。
pub fn render_group_label(theme: &Theme, label: &str) -> Div {
    div()
        .text_size(ui_rem(12.))
        .line_height(ui_rem(18.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme.colors.text_secondary)
        .child(label.to_owned())
}

/// 滚动区内的内容列：占满可用宽度，保留左右与上下留白。
fn content_column(content: impl IntoElement) -> Div {
    div()
        .w_full()
        .px(px(24.))
        .pt(px(8.))
        .pb(px(24.))
        .child(content)
}

/// 搜索结果滚动区域。
pub fn render_results_scroll(children: Vec<AnyElement>) -> Stateful<Div> {
    div()
        .id("settings-search-results")
        .flex_1()
        .min_h(px(0.))
        .overflow_y_scroll()
        .child(content_column(
            div().flex().flex_col().gap(px(12.)).children(children),
        ))
}

/// 分页内容滚动区域。
pub fn render_content_scroll(content: impl IntoElement) -> Stateful<Div> {
    div()
        .id("settings-page-scroll")
        .flex_1()
        .min_h(px(0.))
        .overflow_y_scroll()
        .child(content_column(content))
}
