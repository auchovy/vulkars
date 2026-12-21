// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 检索书架：检索状态机四个阶段的空状态、结果说明与命中卡片。

use gpui::{App, Div, FontWeight, Stateful, Window, div, prelude::*, px};

use crate::theme::Theme;
use crate::widgets;

use super::{KnowledgeAction, click};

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
    Searching {
        query: &'a str,
    },
    Failed {
        query: &'a str,
        message: &'a str,
    },
    Ready(SearchReadyView<'a>),
}

/// 渲染检索面：标题、状态文案、空状态或命中结果卡片。
pub fn render<F>(theme: &Theme, view: &SearchView<'_>, on_action: &F) -> Stateful<Div>
where
    F: Fn(KnowledgeAction, &mut Window, &mut App) + Clone + 'static,
{
    let mut body = div()
        .id("kb-search-scroll")
        .flex_1()
        .min_h(px(0.))
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap_4()
        .p_6();

    body = body.child(
        div()
            .text_size(px(20.))
            .font_weight(FontWeight::SEMIBOLD)
            .child("检索书架"),
    );

    match view {
        SearchView::Idle => {
            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(widgets::empty_state_with_icon(
                        theme,
                        "◫",
                        "搜索你的知识",
                        "输入关键词，搜索所有已建立索引的知识库。结果来自服务端索引，无需先打开文档。",
                    ))
                    .child(
                        div().flex().gap_2().child(widgets::compact_button(
                            theme,
                            "kb-search-demo",
                            "搜索示例「索引」",
                            true,
                            click(on_action, KnowledgeAction::SearchDemo),
                        )),
                    ),
            );
        }
        SearchView::Searching { query } => {
            let hint = format!("正在检索「{query}」，结果返回后自动显示。");
            body = body.child(widgets::empty_state_with_icon(
                theme,
                "◫",
                "正在搜索…",
                &hint,
            ));
        }
        SearchView::Failed { query, message } => {
            let hint = format!("「{query}」没有完成检索：{message}");
            body = body.child(widgets::empty_state_with_icon(
                theme,
                "◫",
                "搜索失败",
                &hint,
            ));
        }
        SearchView::Ready(ready) => {
            body = body.child(
                div()
                    .text_size(px(12.))
                    .text_color(theme.colors.text_muted)
                    .child(format!(
                        "{} 条结果 · {} 毫秒 · 关键词「{}」",
                        ready.hits.len(),
                        ready.elapsed,
                        ready.query
                    )),
            );
            if ready.hits.is_empty() {
                let title = format!("没有找到「{}」", ready.query);
                body = body.child(widgets::empty_state_with_icon(
                    theme,
                    "◫",
                    &title,
                    "换一个更短的关键词，或勾选更多知识库。",
                ));
            } else {
                let cards: Vec<Div> = ready
                    .hits
                    .iter()
                    .map(|hit| hit_card(theme, hit))
                    .collect();
                body = body.child(div().flex().flex_col().gap_2().children(cards));
            }
        }
    }
    body
}

fn hit_card(theme: &Theme, hit: &SearchHitView<'_>) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_1()
        .p_4()
        .rounded_lg()
        .border_1()
        .border_color(theme.colors.hairline)
        .bg(theme.colors.raised_bg)
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .text_size(px(14.))
                        .font_weight(FontWeight::MEDIUM)
                        .child(hit.title.to_owned()),
                )
                .child(div().flex_1())
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(theme.colors.text_muted)
                        .child(format!("相关度 {:.2}", hit.score)),
                ),
        )
        .child(
            div()
                .text_size(px(13.))
                .text_color(theme.colors.text_secondary)
                .child(hit.snippet.to_owned()),
        )
        .child(
            div()
                .text_size(px(11.))
                .text_color(theme.colors.text_muted)
                .child(format!("{} · {}", hit.library_name, hit.path)),
        )
}
