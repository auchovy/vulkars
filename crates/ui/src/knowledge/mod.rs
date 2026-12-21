// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 知识库视觉组件：页头、书架、书本（目录 + 阅读页）与全文检索。
//!
//! 组件只接收借用视图与 `Window`/`App` 级回调；工作区状态、知识库数据、
//! 预览与检索状态机、导入任务由 app 层维护并投影成视图。

pub mod book;
pub mod reader;
pub mod screen;
pub mod search;
pub mod shelf;

use gpui::{App, ClickEvent, Window};

pub use book::{
    BookView, ChapterListView, ChapterRowView, ImportBannerView, OpenBookView, PagerView,
    StatusTab, TocView,
};
pub use reader::{ChapterReaderView, ReaderContentView, ReaderView};
pub use screen::{BodyView, HeaderView, KnowledgeView, render};
pub use search::{SearchHitView, SearchReadyView, SearchView};
pub use shelf::{LibraryCardView, ShelfSort, ShelfView};

/// 知识库屏幕点击动作；视图只上报动作，状态迁移与副作用由 app 层处理。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KnowledgeAction {
    /// 返回书架。
    Back,
    /// 打开检索书架。
    OpenSearch,
    /// 打开书架上的指定知识库。
    OpenLibrary(String),
    /// 切换书架排序。
    SelectSort(ShelfSort),
    /// 切换目录状态筛选。
    SelectStatus(StatusTab),
    /// 打开知识库中的章节并请求预览。
    OpenChapter { library_id: String, path: String },
    /// 重新请求当前章节正文。
    OpenFile(String),
    /// 目录上一页。
    PrevPage,
    /// 目录下一页。
    NextPage,
    /// 触发检索示例。
    SearchDemo,
}

pub(crate) fn click<F>(
    on_action: &F,
    action: KnowledgeAction,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static
where
    F: Fn(KnowledgeAction, &mut Window, &mut App) + Clone + 'static,
{
    let handler = on_action.clone();
    move |_, window, cx| handler(action.clone(), window, cx)
}
