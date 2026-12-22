// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 书架面：标题与汇总统计、排序按钮、空态引导、知识库卡片网格与页脚说明。

use gpui::prelude::*;
use gpui::{AnyElement, App, Div, Stateful, Window, div, px};

use ui::icons::Icon;
use ui::module;
use ui::theme::Theme;

use crate::knowledge::workspace::LibrarySort;

use super::{KnowledgeAction, click};

/// 单张知识库卡片的数据投影。
pub struct LibraryCardView<'a> {
    pub id: &'a str,
    pub name: &'a str,
    /// 首导入来源的短名称；没有来源时由调用方传入空串。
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
    pub query: &'a str,
    pub sort: LibrarySort,
}

/// 渲染书架面：标题、汇总、排序与卡片网格或空状态。
pub(crate) fn render<F>(theme: &Theme, view: &ShelfView<'_>, on_action: &F) -> Stateful<Div>
where
    F: Fn(KnowledgeAction, &mut Window, &mut App) + Clone + 'static,
{
    let sort = module::sort_line(
        theme,
        "kb-shelf-sort",
        view.sort.label(),
        click(on_action, KnowledgeAction::SelectSort(view.sort.next())),
    );
    let head = div()
        .flex()
        .items_end()
        .justify_between()
        .gap(px(24.))
        .child(module::header(
            theme,
            "书架",
            None,
            Some(view.summary),
            Vec::new(),
        ))
        .child(div().flex_none().pb(px(2.)).child(sort));

    let mut children: Vec<AnyElement> = vec![head.into_any_element()];
    children.push(content(theme, view, on_action));
    children
        .push(module::foot_note(theme, format!("按{}排列", view.sort.label())).into_any_element());

    module::page("knowledge-shelf-page", false, children)
}

fn content<F>(theme: &Theme, view: &ShelfView<'_>, on_action: &F) -> AnyElement
where
    F: Fn(KnowledgeAction, &mut Window, &mut App) + Clone + 'static,
{
    if view.cards.is_empty() {
        return empty_state(theme, view, on_action);
    }

    let rows: Vec<AnyElement> = view
        .cards
        .chunks(2)
        .map(|chunk| {
            let mut cells: Vec<AnyElement> = chunk
                .iter()
                .map(|card| {
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .child(library_card(theme, card, on_action))
                        .into_any_element()
                })
                .collect();
            if chunk.len() == 1 {
                cells.push(div().flex_1().into_any_element());
            }
            div()
                .flex()
                .items_start()
                .gap(px(16.))
                .children(cells)
                .into_any_element()
        })
        .collect();

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(16.))
        .children(rows)
        .into_any_element()
}

fn empty_state<F>(theme: &Theme, view: &ShelfView<'_>, on_action: &F) -> AnyElement
where
    F: Fn(KnowledgeAction, &mut Window, &mut App) + Clone + 'static,
{
    let query = view.query.trim();
    let (title, hint) = if !query.is_empty() {
        (
            "书架上没有符合条件的知识库",
            "换个书名试试，或清除筛选查看全部藏书。",
        )
    } else if view.libraries_empty {
        if view.loaded {
            (
                "还没有知识库",
                "知识库功能尚未接入服务端；接入后可在这里新建知识库并导入文件。",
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

    let action = if query.is_empty() {
        module::primary_button(
            theme,
            "kb-empty-new",
            "新建知识库",
            Some(Icon::NewPlus),
            true,
            |_, _, _| {},
        )
        .into_any_element()
    } else {
        module::neutral_button(
            theme,
            "kb-empty-clear",
            "清除筛选",
            None,
            false,
            click(on_action, KnowledgeAction::ClearLibraryQuery),
        )
        .into_any_element()
    };

    div()
        .w_full()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(16.))
        .child(module::empty(theme, Icon::Library, title, hint))
        .child(action)
        .into_any_element()
}

fn library_card<F>(theme: &Theme, card: &LibraryCardView<'_>, on_action: &F) -> Stateful<Div>
where
    F: Fn(KnowledgeAction, &mut Window, &mut App) + Clone + 'static,
{
    let meta = vec![
        module::meta_text(theme, card.source.to_owned()).into_any_element(),
        module::meta_sep(theme).into_any_element(),
        module::meta_text(theme, card.status.to_owned()).into_any_element(),
    ];

    module::card(theme, false)
        .id(format!("kb-library-{}", card.id))
        .cursor_pointer()
        .hover(|style| style.bg(theme.colors.hover_bg))
        .on_click(click(
            on_action,
            KnowledgeAction::OpenLibrary(card.id.to_owned()),
        ))
        .child(module::card_head(
            theme,
            Some(module::glyph(theme, Icon::Library, None)),
            card.name.to_owned(),
            meta,
            None,
        ))
        .when_some(card.description, |el, description| {
            el.child(module::card_desc(theme, description.to_owned()))
        })
        .child(module::card_foot(
            theme,
            vec![module::meta_text(theme, card.meta.to_owned()).into_any_element()],
        ))
}
