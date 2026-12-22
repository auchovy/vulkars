// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 知识库融合页布局：顶部横条（面包屑、搜索、操作按钮）、书架、打开的书本
//! （目录 + 阅读页）与检索书架。对应 Electron `packages/app/src/knowledge/workspace/`。
//!
//! 只负责视图数据与布局组合，通用组件来自 `crate::module`；状态、数据投影与
//! 动作接线由 [`super::screen`] 负责。

mod book;
mod search;
mod shelf;
mod topbar;

use gpui::{App, ClickEvent, Div, FocusHandle, KeyDownEvent, Window, prelude::*};

use theme::Theme;

use super::workspace::{LibrarySort, StatusFilter, WorkspaceView};

pub use book::{
    BookView, ChapterListView, ChapterReaderView, ChapterRowView, ImportBannerView, OpenBookView,
    PagerView, ReaderContentView, ReaderView, StatusTab, TocView,
};
pub use search::{SearchHitView, SearchReadyView, SearchView};
pub use shelf::{LibraryCardView, ShelfView};

/// 知识库交互动作；只携带轻量值，状态迁移与副作用由 app 层处理。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KnowledgeAction {
    /// 返回书架。
    Back,
    /// 打开检索书架。
    OpenSearch,
    /// 打开书架上的指定知识库。
    OpenLibrary(String),
    /// 切换书架排序。
    SelectSort(LibrarySort),
    /// 切换目录状态筛选。
    SelectStatus(StatusFilter),
    /// 打开知识库中的章节并请求预览。
    OpenChapter { library_id: String, path: String },
    /// 重新请求当前章节正文。
    OpenFile(String),
    /// 目录上一页。
    PrevPage,
    /// 目录下一页。
    NextPage,
    /// 清除书架筛选。
    ClearLibraryQuery,
}

/// 知识库屏幕当前展示的面。
pub enum BodyView<'a> {
    Shelf(ShelfView<'a>),
    Book(BookView<'a>),
    Search(SearchView<'a>),
}

/// 知识库屏幕整体视图。
pub struct KnowledgeView<'a> {
    pub view: WorkspaceView,
    /// 顶部面包屑尾部：书架 / 库名 / 检索书架。
    pub crumb: &'a str,
    pub library_query: &'a str,
    pub search_focus: &'a FocusHandle,
    pub body: BodyView<'a>,
}

/// 渲染知识库屏幕：顶部横条在上，书架 / 书本 / 检索面占据剩余空间。
pub fn render<F, K, C>(
    theme: &Theme,
    view: &KnowledgeView<'_>,
    on_action: F,
    on_library_key: K,
    on_library_click: C,
) -> Div
where
    F: Fn(KnowledgeAction, &mut Window, &mut App) + Clone + 'static,
    K: Fn(&KeyDownEvent, &mut Window, &mut App) + 'static,
    C: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    let bar = topbar::render(theme, view, &on_action, on_library_key, on_library_click);
    let body = match &view.body {
        BodyView::Shelf(shelf) => shelf::render(theme, shelf, &on_action).into_any_element(),
        BodyView::Book(book) => book::render(theme, book, &on_action),
        BodyView::Search(search) => search::render(theme, search).into_any_element(),
    };
    crate::shell::page::panel().child(bar).child(body)
}

pub(crate) fn click<F>(
    on_action: &F,
    action: KnowledgeAction,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static
where
    F: Fn(KnowledgeAction, &mut Window, &mut App) + Clone + 'static,
{
    let handler = on_action.clone();
    move |_, window, cx| {
        cx.stop_propagation();
        handler(action.clone(), window, cx);
    }
}
