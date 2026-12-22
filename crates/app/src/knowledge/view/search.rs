// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 检索书架：检索状态机四个阶段的空状态、结果说明与命中卡片。

use gpui::prelude::*;
use gpui::{AnyElement, Div, Stateful, div, px};

use ui::icons::Icon;
use crate::module;
use theme::{Theme, ui_rem};

/// 单条检索命中的只读数据。
pub struct SearchHitView<'a> {
    pub title: &'a str,
    pub snippet: &'a str,
    pub score: f32,
    pub library_name: &'a str,
    pub path: &'a str,
}

/// 检索完成后的结果视图。
pub struct SearchReadyView<'a> {
    pub query: &'a str,
    pub elapsed: u64,
    pub hits: &'a [SearchHitView<'a>],
}

/// 检索面各阶段视图。
pub enum SearchView<'a> {
    Idle,
    Searching { query: &'a str },
    Failed { query: &'a str, message: &'a str },
    Ready(SearchReadyView<'a>),
}

/// 渲染检索面：标题、状态文案、空状态或命中结果卡片。
pub(crate) fn render(theme: &Theme, view: &SearchView<'_>) -> Stateful<Div> {
    let note = match view {
        SearchView::Ready(ready) => {
            format!("{} 条结果 · {} 毫秒", ready.hits.len(), ready.elapsed)
        }
        SearchView::Searching { query } => format!("正在搜索「{query}」…"),
        SearchView::Failed { .. } => "搜索失败".to_string(),
        SearchView::Idle => "检索接口尚未接入".to_string(),
    };

    let mut children: Vec<AnyElement> =
        vec![module::header(theme, "检索书架", None, Some(&note), Vec::new()).into_any_element()];
    children.push(match view {
        SearchView::Idle => idle(theme),
        SearchView::Searching { query } => {
            let hint = format!("正在检索「{query}」，结果返回后自动显示。");
            centered(theme, Icon::NewMagnifyingGlass, "正在搜索…", &hint)
        }
        SearchView::Failed { query, message } => {
            let hint = format!("「{query}」没有完成检索：{message}");
            centered(theme, Icon::NewMagnifyingGlass, "搜索失败", &hint)
        }
        SearchView::Ready(ready_data) => ready(theme, ready_data),
    });

    module::page("knowledge-search-page", false, children)
}

fn idle(theme: &Theme) -> AnyElement {
    div()
        .w_full()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(16.))
        .child(module::empty(
            theme,
            Icon::NewMagnifyingGlass,
            "检索尚未接入",
            "服务端提供知识库检索接口后，可在这里输入关键词搜索已建立索引的知识库。",
        ))
        .into_any_element()
}

fn centered(theme: &Theme, icon: Icon, title: &str, hint: &str) -> AnyElement {
    div()
        .w_full()
        .flex()
        .justify_center()
        .child(module::empty(theme, icon, title, hint))
        .into_any_element()
}

fn ready(theme: &Theme, ready: &SearchReadyView<'_>) -> AnyElement {
    let note = format!(
        "{} 条结果 · {} 毫秒 · 关键词「{}」",
        ready.hits.len(),
        ready.elapsed,
        ready.query
    );
    if ready.hits.is_empty() {
        let title = format!("没有找到「{}」", ready.query);
        return div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(module::hint(theme, note))
            .child(module::empty(
                theme,
                Icon::NewMagnifyingGlass,
                &title,
                "换一个更短的关键词，或勾选更多知识库。",
            ))
            .into_any_element();
    }

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(12.))
        .child(module::hint(theme, note))
        .children(
            ready
                .hits
                .iter()
                .map(|hit| hit_card(theme, hit).into_any_element()),
        )
        .into_any_element()
}

fn hit_card(theme: &Theme, hit: &SearchHitView<'_>) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(4.))
        .p(px(16.))
        .rounded(px(12.))
        .bg(theme.colors.titlebar_bg)
        .shadow(vec![module::inset_hairline(theme.colors.border_muted)])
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
                        .text_size(ui_rem(14.))
                        .line_height(ui_rem(20.))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(theme.colors.text_base)
                        .child(hit.title.to_owned()),
                )
                .child(module::hint(theme, format!("相关度 {:.2}", hit.score))),
        )
        .child(module::body_text(theme, hit.snippet.to_owned()))
        .child(module::hint(
            theme,
            format!("{} · {}", hit.library_name, hit.path),
        ))
}
