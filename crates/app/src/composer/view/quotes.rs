// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 输入区引用条视觉组件：引用 chip 与移除按钮。

use gpui::{App, ClickEvent, Div, Stateful, Window, div, prelude::*, px};

use theme::{Theme, ui_rem};

/// 一条引用的视图数据。
pub struct QuoteView<'a> {
    pub id: u64,
    pub preview: &'a str,
}

/// 渲染引用条；`on_remove` 收到被点击移除的引用 id。
pub fn render(
    theme: &Theme,
    quotes: &[QuoteView<'_>],
    on_remove: impl Fn(u64, &ClickEvent, &mut Window, &mut App) + Clone + 'static,
) -> Stateful<Div> {
    super::chip::strip("composer-quotes").children(quotes.iter().map(|quote| {
        let handler = on_remove.clone();
        let id = quote.id;
        chip(theme, quote, move |event, window, cx| {
            handler(id, event, window, cx)
        })
    }))
}

fn chip(
    theme: &Theme,
    quote: &QuoteView<'_>,
    on_remove: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let id = quote.id;
    super::chip::surface(theme, format!("composer-quote-{id}"))
        .child(
            div()
                .size(px(22.))
                .flex_shrink_0()
                .rounded_md()
                .flex()
                .items_center()
                .justify_center()
                .bg(theme.colors.raised_bg)
                .text_size(ui_rem(12.))
                .line_height(ui_rem(16.))
                .text_color(theme.colors.text_secondary)
                .child("引"),
        )
        .child(
            div()
                .max_w(px(260.))
                .truncate()
                .text_size(ui_rem(12.))
                .line_height(ui_rem(16.))
                .text_color(theme.colors.text_base)
                .child(quote.preview.to_owned()),
        )
        .child(super::chip::remove_button(
            theme,
            format!("composer-quote-remove-{id}"),
            on_remove,
        ))
}
