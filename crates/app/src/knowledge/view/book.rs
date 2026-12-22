// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 书本面：左侧目录（状态筛选、导入进度、章节列表与分页）与右侧阅读页。

use gpui::prelude::*;
use gpui::{AnyElement, App, Div, Stateful, Window, div, px};

use ui::icons::Icon;
use ui::widgets;

use crate::module::{self, Tone};
use theme::{Theme, ui_rem};

use crate::knowledge::workspace::StatusFilter;

use super::{KnowledgeAction, click};

/// 书本面视图：未打开知识库时展示空状态。
pub enum BookView<'a> {
    Empty,
    Open(OpenBookView<'a>),
}

/// 已打开知识库的书本视图。
pub struct OpenBookView<'a> {
    pub library_id: &'a str,
    pub toc: TocView<'a>,
    pub reader: ReaderView<'a>,
}

/// 目录页一次只按一种处理状态收窄章节列表。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatusTab {
    All,
    Ready,
    Busy,
    Flag,
}

impl StatusTab {
    fn options() -> [Self; 4] {
        [Self::All, Self::Ready, Self::Busy, Self::Flag]
    }

    fn id(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Ready => "ready",
            Self::Busy => "busy",
            Self::Flag => "flag",
        }
    }
}

/// 目录栏整体视图。
pub struct TocView<'a> {
    /// 全部状态分组的章节数。
    pub total: usize,
    pub ready: usize,
    pub busy: usize,
    pub flag: usize,
    pub status: StatusTab,
    pub import: Option<ImportBannerView<'a>>,
    pub chapters: ChapterListView<'a>,
}

/// 进行中的导入横幅。
pub struct ImportBannerView<'a> {
    /// 阶段与进度：`扫描文件：1 / 3`。
    pub line: &'a str,
    pub current: Option<&'a str>,
}

/// 章节列表的三种展示状态。
pub enum ChapterListView<'a> {
    EmptyLibrary,
    NoMatch,
    Paged {
        rows: &'a [ChapterRowView<'a>],
        pager: PagerView<'a>,
    },
}

/// 目录分页栏文案。
pub struct PagerView<'a> {
    pub range: &'a str,
    pub page: &'a str,
    pub has_prev: bool,
    pub has_next: bool,
}

/// 目录中的单份资料行。
pub struct ChapterRowView<'a> {
    pub path: &'a str,
    pub name: &'a str,
    pub status: &'a str,
    pub failed: bool,
    pub folder: &'a str,
    pub meta: &'a str,
    pub selected: bool,
}

/// 渲染书本面：左侧目录与右侧阅读页，或未打开知识库时的空状态。
pub(crate) fn render<F>(theme: &Theme, view: &BookView<'_>, on_action: &F) -> AnyElement
where
    F: Fn(KnowledgeAction, &mut Window, &mut App) + Clone + 'static,
{
    match view {
        BookView::Empty => module::page(
            "knowledge-book-empty",
            false,
            vec![
                module::empty(
                    theme,
                    Icon::Library,
                    "尚未打开知识库",
                    "从书架选择一本知识库后在这里阅读目录与正文。",
                )
                .into_any_element(),
            ],
        )
        .into_any_element(),
        BookView::Open(book) => {
            let toc = render_toc(theme, book, on_action);
            let reader = reader(theme, book, on_action);
            div()
                .flex_1()
                .min_h(px(0.))
                .flex()
                .flex_row()
                .overflow_hidden()
                .child(toc)
                .child(reader)
                .into_any_element()
        }
    }
}

fn render_toc<F>(theme: &Theme, book: &OpenBookView<'_>, on_action: &F) -> Div
where
    F: Fn(KnowledgeAction, &mut Window, &mut App) + Clone + 'static,
{
    let view = &book.toc;
    let mut toc = div()
        .w(px(300.))
        .flex_none()
        .h_full()
        .min_h(px(0.))
        .flex()
        .flex_col()
        .border_r_1()
        .border_color(theme.colors.border_muted)
        .child(
            div()
                .flex_shrink_0()
                .flex()
                .flex_col()
                .gap(px(8.))
                .p(px(16.))
                .border_b_1()
                .border_color(theme.colors.border_muted)
                .child(module::section_title(theme, "目录"))
                .child(module::hint(theme, format!("{} 份资料", view.total)))
                .child(status_filter_row(theme, view, on_action)),
        );

    if let Some(job) = &view.import {
        toc = toc.child(
            div()
                .flex_shrink_0()
                .mx(px(16.))
                .mt(px(12.))
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(module::status_box(theme, job.line.to_owned(), Tone::Accent))
                .when_some(job.current, |el, current| {
                    el.child(module::hint(theme, current.to_owned()))
                }),
        );
    }

    match &view.chapters {
        ChapterListView::EmptyLibrary => toc.child(div().p(px(16.)).child(module::empty(
            theme,
            Icon::FileDocument,
            "这个知识库还是空的",
            "添加资料，或拖入文件夹为其中的文档建立索引。",
        ))),
        ChapterListView::NoMatch => toc.child(div().p(px(16.)).child(module::empty(
            theme,
            Icon::NewMagnifyingGlass,
            "没有符合条件的资料",
            "换个关键词，或清除筛选条件。",
        ))),
        ChapterListView::Paged { rows, pager } => {
            let rows: Vec<Stateful<Div>> = rows
                .iter()
                .map(|row| chapter_row(theme, book.library_id, row, on_action))
                .collect();
            toc.child(
                div()
                    .id("kb-chapters-scroll")
                    .flex_1()
                    .min_h(px(0.))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .p(px(8.))
                    .children(rows),
            )
            .child(pager_row(theme, pager, on_action))
        }
    }
}

fn status_filter_row<F>(theme: &Theme, view: &TocView<'_>, on_action: &F) -> Div
where
    F: Fn(KnowledgeAction, &mut Window, &mut App) + Clone + 'static,
{
    let chips = StatusTab::options().into_iter().map(|tab| {
        let selected = tab == view.status;
        let filter = match tab {
            StatusTab::All => StatusFilter::All,
            StatusTab::Ready => StatusFilter::Ready,
            StatusTab::Busy => StatusFilter::Busy,
            StatusTab::Flag => StatusFilter::Flag,
        };
        let count = match tab {
            StatusTab::All => view.total,
            StatusTab::Ready => view.ready,
            StatusTab::Busy => view.busy,
            StatusTab::Flag => view.flag,
        };
        let label = match tab {
            StatusTab::All => format!("全部 {count}"),
            StatusTab::Ready => format!("就绪 {count}"),
            StatusTab::Busy => format!("处理中 {count}"),
            StatusTab::Flag => format!("失败 {count}"),
        };
        widgets::chip(
            theme,
            format!("kb-status-{}", tab.id()),
            label,
            selected,
            click(on_action, KnowledgeAction::SelectStatus(filter)),
        )
        .into_any_element()
    });
    widgets::chip_group(theme, chips.collect())
}

fn chapter_row<F>(
    theme: &Theme,
    library_id: &str,
    row: &ChapterRowView<'_>,
    on_action: &F,
) -> Stateful<Div>
where
    F: Fn(KnowledgeAction, &mut Window, &mut App) + Clone + 'static,
{
    let status_color = if row.failed {
        theme.colors.danger
    } else {
        theme.colors.text_muted
    };
    let folder = if row.folder.is_empty() {
        "根目录".to_owned()
    } else {
        row.folder.to_owned()
    };

    div()
        .id(format!("kb-file-{}", row.path))
        .flex()
        .flex_col()
        .gap(px(2.))
        .px(px(8.))
        .py(px(6.))
        .rounded(px(8.))
        .cursor_pointer()
        .hover(|style| style.bg(theme.colors.hover_bg))
        .when(row.selected, |el| el.bg(theme.colors.active_bg))
        .on_click(click(
            on_action,
            KnowledgeAction::OpenChapter {
                library_id: library_id.to_owned(),
                path: row.path.to_owned(),
            },
        ))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .truncate()
                        .text_size(ui_rem(13.))
                        .line_height(ui_rem(18.))
                        .text_color(theme.colors.text_base)
                        .child(row.name.to_owned()),
                )
                .child(
                    div()
                        .flex_none()
                        .text_size(ui_rem(11.))
                        .line_height(ui_rem(16.))
                        .text_color(status_color)
                        .child(row.status.to_owned()),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .truncate()
                        .text_size(ui_rem(11.))
                        .line_height(ui_rem(16.))
                        .text_color(theme.colors.text_muted)
                        .child(folder),
                )
                .child(
                    div()
                        .flex_none()
                        .text_size(ui_rem(11.))
                        .line_height(ui_rem(16.))
                        .text_color(theme.colors.text_weak)
                        .child(row.meta.to_owned()),
                ),
        )
}

fn pager_row<F>(theme: &Theme, pager: &PagerView<'_>, on_action: &F) -> Div
where
    F: Fn(KnowledgeAction, &mut Window, &mut App) + Clone + 'static,
{
    div()
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(8.))
        .px(px(16.))
        .py(px(12.))
        .border_t_1()
        .border_color(theme.colors.border_muted)
        .child(module::hint(theme, pager.range.to_owned()))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(module::neutral_button(
                    theme,
                    "kb-prev-page",
                    "上一页",
                    None,
                    !pager.has_prev,
                    click(on_action, KnowledgeAction::PrevPage),
                ))
                .child(module::hint(theme, pager.page.to_owned()))
                .child(module::neutral_button(
                    theme,
                    "kb-next-page",
                    "下一页",
                    None,
                    !pager.has_next,
                    click(on_action, KnowledgeAction::NextPage),
                )),
        )
}

/// 阅读页视图。
pub enum ReaderView<'a> {
    /// 尚未从目录打开章节。
    NoChapter,
    /// 已选章节不在知识库文件列表中。
    MissingFile,
    Open(ChapterReaderView<'a>),
}

/// 已打开章节的阅读页数据。
pub struct ChapterReaderView<'a> {
    pub kicker: &'a str,
    pub title: &'a str,
    pub meta: &'a str,
    pub content: ReaderContentView<'a>,
    pub footer: &'a str,
    /// 章节路径，用于「打开」按钮重新请求正文。
    pub path: &'a str,
}

/// 正文区的预览状态。
#[derive(Clone, Copy)]
pub enum ReaderContentView<'a> {
    Empty,
    Loading,
    Ready(&'a str),
    Failed(&'a str),
}

fn reader<F>(theme: &Theme, book: &OpenBookView<'_>, on_action: &F) -> Div
where
    F: Fn(KnowledgeAction, &mut Window, &mut App) + Clone + 'static,
{
    let pane = div()
        .flex_1()
        .min_w(px(0.))
        .min_h(px(0.))
        .h_full()
        .flex()
        .flex_col();

    match &book.reader {
        ReaderView::NoChapter => pane.child(centered_empty(
            theme,
            Icon::FileDocument,
            "尚未打开章节",
            "从左侧目录选一章，或为这本书添加文档。",
        )),
        ReaderView::MissingFile => pane.child(centered_empty(
            theme,
            Icon::FileDocument,
            "这份资料已不在知识库中",
            "刷新知识库或从目录重新选择一份资料。",
        )),
        ReaderView::Open(reader) => render_open(theme, pane, reader, on_action),
    }
}

fn render_open<F>(theme: &Theme, pane: Div, reader: &ChapterReaderView<'_>, on_action: &F) -> Div
where
    F: Fn(KnowledgeAction, &mut Window, &mut App) + Clone + 'static,
{
    let content = match reader.content {
        ReaderContentView::Empty => module::empty(
            theme,
            Icon::FileDocument,
            "尚未打开章节",
            "从左侧目录选一章，或为这本书添加文档。",
        ),
        ReaderContentView::Loading => module::empty(
            theme,
            Icon::FileDocument,
            "正在加载文档…",
            "稍候即可阅读这份资料的正文。",
        ),
        ReaderContentView::Ready(text) => div()
            .text_size(ui_rem(14.))
            .line_height(ui_rem(22.))
            .text_color(theme.colors.text_base)
            .child(text.to_owned()),
        ReaderContentView::Failed(message) => {
            module::status_box(theme, format!("无法读取这份文档：{message}"), Tone::Danger)
        }
    };

    let header = div()
        .flex_shrink_0()
        .flex()
        .flex_col()
        .gap(px(4.))
        .px(px(24.))
        .py(px(16.))
        .border_b_1()
        .border_color(theme.colors.border_muted)
        .child(
            div()
                .text_size(ui_rem(11.))
                .line_height(ui_rem(16.))
                .text_color(theme.colors.text_muted)
                .child(reader.kicker.to_owned()),
        )
        .child(
            div()
                .text_size(ui_rem(20.))
                .line_height(ui_rem(28.))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(theme.colors.text_base)
                .child(reader.title.to_owned()),
        )
        .child(
            div()
                .text_size(ui_rem(11.))
                .line_height(ui_rem(16.))
                .text_color(theme.colors.text_muted)
                .child(reader.meta.to_owned()),
        );

    let open_btn = module::neutral_button(
        theme,
        "kb-open-doc",
        "打开",
        None,
        false,
        click(on_action, KnowledgeAction::OpenFile(reader.path.to_owned())),
    );

    pane.child(header).child(
        div()
            .id("kb-reader-scroll")
            .flex_1()
            .min_h(px(0.))
            .overflow_y_scroll()
            .px(px(24.))
            .py(px(20.))
            .child(
                div()
                    .max_w(theme.layout.conversation_max_width)
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .child(content)
                    .child(module::action_row(vec![
                        open_btn.into_any_element(),
                        module::hint(theme, reader.footer.to_owned()).into_any_element(),
                    ])),
            ),
    )
}

fn centered_empty(theme: &Theme, icon: Icon, title: &str, hint: &str) -> Div {
    div()
        .flex_1()
        .flex()
        .items_center()
        .justify_center()
        .child(module::empty(theme, icon, title, hint))
}
