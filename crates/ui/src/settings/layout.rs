// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 设置页布局组件：标题、纵向容器、分组卡片、行与说明文字。

use gpui::{
    AnyElement, Div, FontWeight, SharedString, div, prelude::*, px, relative,
};

use crate::theme::Theme;

/// 分页标题与说明。
pub fn page_header(theme: &Theme, title: &str, description: &str) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(
            div()
                .text_size(px(20.))
                .line_height(relative(1.4))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.colors.text_base)
                .child(title.to_owned()),
        )
        .child(
            div()
                .text_size(px(13.))
                .line_height(relative(1.5))
                .text_color(theme.colors.text_secondary)
                .child(description.to_owned()),
        )
}

/// 页面内容的纵向容器。
pub fn page_body(children: Vec<AnyElement>) -> Div {
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap_6()
        .children(children)
}

/// 带可选标题的一组卡片行。
pub fn section(theme: &Theme, title: Option<&str>, rows: Vec<AnyElement>) -> Div {
    let section = div().w_full().flex().flex_col().gap_2();
    let section = match title {
        Some(title) => section.child(
            div()
                .text_size(px(13.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.colors.text_secondary)
                .child(title.to_owned()),
        ),
        None => section,
    };
    section.child(card(theme, rows))
}

/// 卡片容器；行之间用发丝线分隔。
pub fn card(theme: &Theme, rows: Vec<AnyElement>) -> Div {
    let mut column = div()
        .w_full()
        .flex()
        .flex_col()
        .rounded_lg()
        .border_1()
        .border_color(theme.colors.hairline)
        .bg(theme.colors.raised_bg)
        .overflow_hidden();
    for (index, row) in rows.into_iter().enumerate() {
        if index > 0 {
            column = column.child(div().w_full().h(px(1.)).bg(theme.colors.hairline));
        }
        column = column.child(row);
    }
    column
}

/// 一行设置：左侧标题与说明，右侧由调用方追加控件。
pub fn row(
    theme: &Theme,
    title: impl Into<SharedString>,
    description: impl Into<SharedString>,
) -> Div {
    let title = title.into();
    let description = description.into();
    div()
        .px_4()
        .py_3()
        .flex()
        .items_center()
        .justify_between()
        .gap_4()
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .text_size(px(14.))
                        .line_height(relative(1.4))
                        .text_color(theme.colors.text_base)
                        .child(title),
                )
                .when(!description.is_empty(), |el| {
                    el.child(
                        div()
                            .text_size(px(12.))
                            .line_height(relative(1.5))
                            .text_color(theme.colors.text_muted)
                            .child(description),
                    )
                }),
        )
}

/// 页内横向控件组：等高居中对齐、8px 间距。
pub fn controls_row() -> Div {
    div().flex().items_center().gap_2()
}

/// 搜索框与右侧操作按钮的横向行，搜索框占满剩余宽度。
pub fn search_row(search: impl IntoElement, action: impl IntoElement) -> Div {
    div()
        .flex()
        .items_center()
        .gap_2()
        .child(div().flex_1().min_w(px(0.)).child(search))
        .child(action)
}

/// 关于页的产品介绍块：标题与两段说明文字。
pub fn about_intro(
    theme: &Theme,
    title: impl Into<SharedString>,
    description: impl Into<SharedString>,
    detail: impl Into<SharedString>,
) -> Div {
    let title = title.into();
    let description = description.into();
    let detail = detail.into();
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(6.))
        .child(
            div()
                .text_size(px(14.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.colors.text_base)
                .child(title),
        )
        .child(
            div()
                .text_size(px(12.))
                .line_height(relative(1.5))
                .text_color(theme.colors.text_secondary)
                .child(description),
        )
        .child(
            div()
                .text_size(px(12.))
                .line_height(relative(1.5))
                .text_color(theme.colors.text_muted)
                .child(detail),
        )
}

/// 只读状态标签。
pub fn chip(theme: &Theme, label: impl Into<SharedString>) -> Div {
    div()
        .h(px(24.))
        .px_2()
        .flex_shrink_0()
        .flex()
        .items_center()
        .rounded_md()
        .bg(theme.colors.active_bg)
        .text_size(px(12.))
        .text_color(theme.colors.text_secondary)
        .child(label.into())
}

/// 卡片内的说明文字。
pub fn note(theme: &Theme, text: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(12.))
        .line_height(relative(1.5))
        .text_color(theme.colors.text_muted)
        .child(text.into())
}

/// 空状态卡片。
pub fn empty_state(
    theme: &Theme,
    title: impl Into<SharedString>,
    description: impl Into<SharedString>,
) -> Div {
    div()
        .w_full()
        .py(px(40.))
        .px_4()
        .flex()
        .flex_col()
        .items_center()
        .gap_1()
        .rounded_lg()
        .border_1()
        .border_color(theme.colors.hairline)
        .bg(theme.colors.raised_bg)
        .child(
            div()
                .text_size(px(14.))
                .line_height(relative(1.5))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.colors.text_row)
                .child(title.into()),
        )
        .child(
            div()
                .text_size(px(12.))
                .line_height(relative(1.5))
                .text_color(theme.colors.text_muted)
                .child(description.into()),
        )
}
