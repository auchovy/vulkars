// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 书架面：汇总统计、排序工具栏与知识库卡片。

use gpui::{App, Div, FontWeight, Stateful, Window, div, prelude::*, px};

use crate::theme::Theme;
use crate::widgets;

use super::{KnowledgeAction, click};

/// 书架排序方式，对应工作区的最近更新 / 名称 / 文档数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShelfSort {
    Updated,
    Name,
    Count,
}

impl ShelfSort {
    pub fn label(self) -> &'static str {
        match self {
            Self::Updated => "最近更新",
            Self::Name => "名称",
            Self::Count => "文档数",
        }
    }

    pub(crate) const ALL: [ShelfSort; 3] = [Self::Updated, Self::Name, Self::Count];
}

/// 单张知识库卡片的数据投影。
pub struct LibraryCardView<'a> {
    pub id: &'a str,
    pub name: &'a str,
    /// 首导入来源的短名称；没有来源时为「本地」。
    pub source: &'a str,
    pub status: &'a str,
    pub description: Option<&'a str>,
    pub meta: &'a str,
}

/// 书架整体视图数据。
pub struct ShelfView<'a> {
    pub summary: &'a str,
    pub cards: &'a [LibraryCardView<'a>],
    /// 服务端列表是否已返回，用于区分加载中与空书架。
    pub loaded: bool,
    /// 是否有任何知识库，用于区分空书架与筛选无结果。
    pub libraries_empty: bool,
    pub sort: ShelfSort,
}

/// 渲染书架面：标题、汇总、排序工具栏与卡片列表或空状态。
pub fn render<F>(theme: &Theme, view: &ShelfView<'_>, on_action: &F) -> Stateful<Div>
where
    F: Fn(KnowledgeAction, &mut Window, &mut App) + Clone + 'static,
{
    let mut body = div()
        .id("kb-shelf-scroll")
        .flex_1()
        .min_h(px(0.))
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap_4()
        .p_6();

    body = body.child(
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .text_size(px(20.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("书架"),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(theme.colors.text_muted)
                    .child(view.summary.to_owned()),
            ),
    );

    body = body.child(toolbar(theme, view.sort, on_action));

    if view.cards.is_empty() {
        let (title, hint) = if view.libraries_empty {
            if view.loaded {
                (
                    "还没有知识库",
                    "新建知识库后，导入文件夹或文件来建立索引。",
                )
            } else {
                ("正在加载知识库…", "连接服务端后显示全部知识库。")
            }
        } else {
            (
                "书架上没有符合条件的知识库",
                "换个书名试试，或清除筛选查看全部藏书。",
            )
        };
        return body.child(widgets::empty_state_with_icon(theme, "◫", title, hint));
    }

    let cards: Vec<Stateful<Div>> = view
        .cards
        .iter()
        .enumerate()
        .map(|(index, card)| library_card(theme, index, card, on_action))
        .collect();
    body.child(div().flex().flex_col().gap_2().children(cards))
}

fn toolbar<F>(theme: &Theme, sort: ShelfSort, on_action: &F) -> Div
where
    F: Fn(KnowledgeAction, &mut Window, &mut App) + Clone + 'static,
{
    let mut row = div()
        .flex()
        .items_center()
        .gap_2()
        .h(px(36.))
        .px_3()
        .rounded_md()
        .border_1()
        .border_color(theme.colors.hairline)
        .bg(theme.colors.raised_bg)
        .child(
            div()
                .text_size(px(13.))
                .text_color(theme.colors.text_muted)
                .child("搜索知识库"),
        )
        .child(div().flex_1());

    for option in ShelfSort::ALL {
        let selected = option == sort;
        let chip = div()
            .id(format!("kb-sort-{}", option.label()))
            .h(px(26.))
            .px_2()
            .flex()
            .items_center()
            .rounded_md()
            .text_size(px(12.))
            .cursor_pointer()
            .when(selected, |el| {
                el.bg(theme.colors.active_bg)
                    .text_color(theme.colors.text_base)
            })
            .when(!selected, |el| {
                el.text_color(theme.colors.text_secondary)
                    .hover(|style| style.bg(theme.colors.hover_bg))
            })
            .on_click(click(on_action, KnowledgeAction::SelectSort(option)))
            .child(option.label());
        row = row.child(chip);
    }
    row
}

fn library_card<F>(
    theme: &Theme,
    index: usize,
    card: &LibraryCardView<'_>,
    on_action: &F,
) -> Stateful<Div>
where
    F: Fn(KnowledgeAction, &mut Window, &mut App) + Clone + 'static,
{
    let ordinal = format!("{:02}", index + 1);
    let subtitle = format!("{ordinal} · {}", card.source);
    div()
        .id(format!("kb-library-{}", card.id))
        .flex()
        .flex_col()
        .gap_2()
        .p_4()
        .rounded_lg()
        .border_1()
        .border_color(theme.colors.hairline)
        .bg(theme.colors.raised_bg)
        .cursor_pointer()
        .hover(|style| style.bg(theme.colors.active_bg))
        .on_click(click(
            on_action,
            KnowledgeAction::OpenLibrary(card.id.to_owned()),
        ))
        .child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .child(
                    div()
                        .size(px(40.))
                        .rounded_md()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(theme.colors.active_bg)
                        .text_size(px(13.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.colors.text_secondary)
                        .child(ordinal),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_0p5()
                        .child(
                            div()
                                .text_size(px(14.))
                                .font_weight(FontWeight::MEDIUM)
                                .child(card.name.to_owned()),
                        )
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(theme.colors.text_muted)
                                .child(subtitle),
                        ),
                )
                .child(div().flex_1())
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(theme.colors.text_muted)
                        .child(card.status.to_owned()),
                ),
        )
        .when_some(card.description, |el, description| {
            el.child(
                div()
                    .text_size(px(13.))
                    .text_color(theme.colors.text_secondary)
                    .child(description.to_owned()),
            )
        })
        .child(
            div()
                .text_size(px(12.))
                .text_color(theme.colors.text_muted)
                .child(card.meta.to_owned()),
        )
}
