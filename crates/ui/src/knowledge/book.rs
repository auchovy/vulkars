// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 书本面：左侧目录（状态筛选、导入进度、章节列表与分页）与右侧阅读页。

use gpui::{App, Div, FontWeight, Stateful, Window, div, prelude::*, px};

use crate::theme::Theme;
use crate::widgets;

use super::reader::{self, ReaderView};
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
    /// 与工作区状态筛选的标签一致，用作筛选项的稳定元素 id。
    fn label(self) -> &'static str {
        match self {
            Self::All => "全部状态",
            Self::Ready => "已就绪",
            Self::Busy => "处理中",
            Self::Flag => "失败",
        }
    }

    const ALL: [StatusTab; 4] = [Self::All, Self::Ready, Self::Busy, Self::Flag];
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
pub fn render<F>(theme: &Theme, view: &BookView<'_>, on_action: &F) -> Stateful<Div>
where
    F: Fn(KnowledgeAction, &mut Window, &mut App) + Clone + 'static,
{
    match view {
        BookView::Empty => div()
            .id("kb-book-empty")
            .flex_1()
            .flex()
            .items_center()
            .justify_center()
            .child(widgets::empty_state_with_icon(
                theme,
                "◫",
                "尚未打开知识库",
                "从书架选择一本知识库后在这里阅读目录与正文。",
            )),
        BookView::Open(book) => {
            let toc = render_toc(theme, book, on_action);
            let reader = reader::render(theme, &book.reader, on_action);
            div()
                .id("kb-book")
                .flex_1()
                .min_h(px(0.))
                .flex()
                .flex_row()
                .child(toc)
                .child(reader)
        }
    }
}

fn render_toc<F>(theme: &Theme, book: &OpenBookView<'_>, on_action: &F) -> Div
where
    F: Fn(KnowledgeAction, &mut Window, &mut App) + Clone + 'static,
{
    let view = &book.toc;
    let mut toc = div()
        .w(px(320.))
        .flex_shrink_0()
        .h_full()
        .min_h(px(0.))
        .flex()
        .flex_col()
        .border_r_1()
        .border_color(theme.colors.hairline)
        .child(
            div()
                .flex_shrink_0()
                .flex()
                .flex_col()
                .gap_2()
                .p_4()
                .border_b_1()
                .border_color(theme.colors.hairline)
                .child(
                    div()
                        .text_size(px(13.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("目录"),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(theme.colors.text_muted)
                        .child(format!("{} 份资料", view.total)),
                )
                .child(status_filter_row(theme, view, on_action)),
        );

    if let Some(job) = &view.import {
        toc = toc.child(
            div()
                .flex_shrink_0()
                .mx_4()
                .mt_3()
                .p_2()
                .rounded_md()
                .bg(theme.colors.active_bg)
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(theme.colors.text_base)
                        .child(job.line.to_owned()),
                )
                .when_some(job.current, |el, current| {
                    el.child(
                        div()
                            .text_size(px(11.))
                            .text_color(theme.colors.text_muted)
                            .child(current.to_owned()),
                    )
                }),
        );
    }

    match &view.chapters {
        ChapterListView::EmptyLibrary => toc.child(
            div().p_4().child(widgets::empty_state_with_icon(
                theme,
                "◫",
                "这个知识库还是空的",
                "添加资料，或拖入文件夹为其中的文档建立索引。",
            )),
        ),
        ChapterListView::NoMatch => toc.child(
            div().p_4().child(widgets::empty_state_with_icon(
                theme,
                "◫",
                "没有符合条件的资料",
                "换个关键词，或清除筛选条件。",
            )),
        ),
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
                    .p_2()
                    .gap_0p5()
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
    let chips = StatusTab::ALL.into_iter().map(|tab| {
        let selected = tab == view.status;
        let label = match tab {
            StatusTab::All => format!("全部 {}", view.total),
            StatusTab::Ready => format!("就绪 {}", view.ready),
            StatusTab::Busy => format!("处理中 {}", view.busy),
            StatusTab::Flag => format!("失败 {}", view.flag),
        };
        div()
            .id(format!("kb-status-{}", tab.label()))
            .h(px(24.))
            .px_2()
            .flex()
            .items_center()
            .rounded_md()
            .text_size(px(11.))
            .cursor_pointer()
            .when(selected, |el| {
                el.bg(theme.colors.active_bg)
                    .text_color(theme.colors.text_base)
            })
            .when(!selected, |el| {
                el.text_color(theme.colors.text_secondary)
                    .hover(|style| style.bg(theme.colors.hover_bg))
            })
            .on_click(click(on_action, KnowledgeAction::SelectStatus(tab)))
            .child(label)
    });
    div().flex().flex_wrap().gap_1().children(chips)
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
    div()
        .id(format!("kb-file-{}", row.path))
        .flex()
        .flex_col()
        .gap_0p5()
        .px_2()
        .py_1p5()
        .rounded_md()
        .cursor_pointer()
        .hover(|style| style.bg(theme.colors.hover_bg))
        .when(row.selected, |el| el.bg(theme.colors.raised_bg))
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
                .gap_2()
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .truncate()
                        .text_size(px(13.))
                        .text_color(theme.colors.text_base)
                        .child(row.name.to_owned()),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .text_size(px(11.))
                        .text_color(if row.failed {
                            theme.colors.accent
                        } else {
                            theme.colors.text_muted
                        })
                        .child(row.status.to_owned()),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .truncate()
                        .text_size(px(11.))
                        .text_color(theme.colors.text_muted)
                        .child(if row.folder.is_empty() {
                            "根目录".to_owned()
                        } else {
                            row.folder.to_owned()
                        }),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .text_size(px(11.))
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
        .gap_2()
        .px_4()
        .py_3()
        .border_t_1()
        .border_color(theme.colors.hairline)
        .child(
            div()
                .text_size(px(11.))
                .text_color(theme.colors.text_muted)
                .child(pager.range.to_owned()),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap_1()
                .child(widgets::compact_button(
                    theme,
                    "kb-prev-page",
                    "上一页",
                    false,
                    click(on_action, KnowledgeAction::PrevPage),
                ))
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(theme.colors.text_muted)
                        .child(pager.page.to_owned()),
                )
                .child(widgets::compact_button(
                    theme,
                    "kb-next-page",
                    "下一页",
                    false,
                    click(on_action, KnowledgeAction::NextPage),
                )),
        )
}
