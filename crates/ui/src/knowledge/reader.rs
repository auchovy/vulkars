// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 阅读页：章节页头、正文预览状态与底部操作区。

use gpui::{App, Div, FontWeight, Window, div, prelude::*, px};

use crate::theme::Theme;
use crate::widgets;

use super::{KnowledgeAction, click};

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

/// 渲染阅读页：无章节或章节缺失时居中空状态，打开后展示页头与正文滚动区。
pub fn render<F>(theme: &Theme, view: &ReaderView<'_>, on_action: &F) -> Div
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

    match view {
        ReaderView::NoChapter => pane.child(centered_empty(
            theme,
            "尚未打开章节",
            "从左侧目录选一章，或为这本书添加文档。",
        )),
        ReaderView::MissingFile => pane.child(centered_empty(
            theme,
            "这份资料已不在知识库中",
            "刷新知识库或从目录重新选择一份资料。",
        )),
        ReaderView::Open(reader) => render_open(theme, pane, reader, on_action),
    }
}

fn render_open<F>(
    theme: &Theme,
    pane: Div,
    reader: &ChapterReaderView<'_>,
    on_action: &F,
) -> Div
where
    F: Fn(KnowledgeAction, &mut Window, &mut App) + Clone + 'static,
{
    let content = match reader.content {
        ReaderContentView::Empty => widgets::empty_state_with_icon(
            theme,
            "◫",
            "尚未打开章节",
            "从左侧目录选一章，或为这本书添加文档。",
        ),
        ReaderContentView::Loading => widgets::empty_state_with_icon(
            theme,
            "◫",
            "正在加载文档…",
            "稍候即可阅读这份资料的正文。",
        ),
        ReaderContentView::Ready(text) => div()
            .text_size(px(14.))
            .line_height(px(22.))
            .text_color(theme.colors.text_base)
            .child(text.to_owned()),
        ReaderContentView::Failed(message) => widgets::empty_state_with_icon(
            theme,
            "◫",
            "无法读取这份文档",
            message,
        ),
    };

    let header = div()
        .flex_shrink_0()
        .flex()
        .flex_col()
        .gap_1()
        .px_6()
        .py_4()
        .border_b_1()
        .border_color(theme.colors.hairline)
        .child(
            div()
                .text_size(px(11.))
                .text_color(theme.colors.text_muted)
                .child(reader.kicker.to_owned()),
        )
        .child(
            div()
                .text_size(px(20.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(reader.title.to_owned()),
        )
        .child(
            div()
                .text_size(px(11.))
                .text_color(theme.colors.text_muted)
                .child(reader.meta.to_owned()),
        );

    let open_btn = widgets::compact_button(
        theme,
        "kb-open-doc",
        "打开",
        true,
        click(on_action, KnowledgeAction::OpenFile(reader.path.to_owned())),
    );

    pane.child(header).child(
        div()
            .id("kb-reader-scroll")
            .flex_1()
            .min_h(px(0.))
            .overflow_y_scroll()
            .px_6()
            .py_5()
            .child(
                div()
                    .max_w(theme.layout.conversation_max_width)
                    .flex()
                    .flex_col()
                    .gap_4()
                    .child(content)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(open_btn)
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(theme.colors.text_muted)
                                    .child(reader.footer.to_owned()),
                            ),
                    ),
            ),
    )
}

fn centered_empty(theme: &Theme, title: &str, hint: &str) -> Div {
    div()
        .flex_1()
        .flex()
        .items_center()
        .justify_center()
        .child(widgets::empty_state_with_icon(
            theme, "◫", title, hint,
        ))
}
