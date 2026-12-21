// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 知识库屏幕骨架：页头与书架 / 书本 / 检索三个面的分发。

use gpui::{App, Div, FontWeight, Window, div, prelude::*, px};

use crate::theme::Theme;
use crate::widgets;

use super::book::{self, BookView};
use super::search::{self, SearchView};
use super::shelf::{self, ShelfView};
use super::{KnowledgeAction, click};

/// 页头视图：标题、返回与搜索按钮可见性、右侧摘要文案。
#[derive(Clone, Copy)]
pub struct HeaderView<'a> {
    pub title: &'a str,
    pub show_back: bool,
    pub show_search: bool,
    pub note: &'a str,
}

/// 知识库屏幕当前展示的面。
pub enum BodyView<'a> {
    Shelf(ShelfView<'a>),
    Book(BookView<'a>),
    Search(SearchView<'a>),
}

/// 知识库屏幕整体视图。
pub struct KnowledgeView<'a> {
    pub header: HeaderView<'a>,
    pub body: BodyView<'a>,
}

/// 渲染知识库屏幕：页头在上，书架 / 书本 / 检索面占据剩余空间。
pub fn render<F>(theme: &Theme, view: &KnowledgeView<'_>, on_action: F) -> Div
where
    F: Fn(KnowledgeAction, &mut Window, &mut App) + Clone + 'static,
{
    let header = header(theme, &view.header, &on_action);
    let body = match &view.body {
        BodyView::Shelf(shelf) => shelf::render(theme, shelf, &on_action),
        BodyView::Book(book) => book::render(theme, book, &on_action),
        BodyView::Search(search) => search::render(theme, search, &on_action),
    };
    crate::shell::page::panel().child(header).child(body)
}

fn header<F>(theme: &Theme, view: &HeaderView<'_>, on_action: &F) -> Div
where
    F: Fn(KnowledgeAction, &mut Window, &mut App) + Clone + 'static,
{
    let mut header = div()
        .flex_shrink_0()
        .h(theme.layout.titlebar_height)
        .px_5()
        .flex()
        .items_center()
        .gap_3()
        .border_b_1()
        .border_color(theme.colors.hairline)
        .bg(theme.colors.titlebar_bg)
        // Windows 主区左上角为圆角，贴角的页面头部背景同样收圆角。
        .when(cfg!(target_os = "windows"), |el| {
            el.rounded_tl(theme.layout.radius_card)
        });

    if view.show_back {
        header = header.child(widgets::compact_button(
            theme,
            "kb-back",
            "‹ 返回知识库",
            false,
            click(on_action, KnowledgeAction::Back),
        ));
    }
    header = header.child(
        div()
            .text_size(px(15.))
            .font_weight(FontWeight::SEMIBOLD)
            .child(view.title.to_owned()),
    );
    header = header.child(div().flex_1());
    if view.show_search {
        header = header.child(widgets::compact_button(
            theme,
            "kb-search",
            "搜索知识",
            false,
            click(on_action, KnowledgeAction::OpenSearch),
        ));
    }
    header.child(
        div()
            .text_size(px(12.))
            .text_color(theme.colors.text_muted)
            .child(view.note.to_owned()),
    )
}
