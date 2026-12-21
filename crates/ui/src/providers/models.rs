// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 模型列表面板：搜索框、模型行、变体与收藏按钮。

use gpui::{
    App, ClickEvent, Div, FocusHandle, KeyDownEvent, SharedString, Window, div, prelude::*, px,
};

use crate::theme::Theme;

/// 模型行视图。
pub struct ModelRowView<'a> {
    pub key: &'a str,
    pub display_name: &'a str,
    pub provider_id: &'a str,
    pub selected: bool,
    pub favorite: bool,
    pub variant: Option<&'a str>,
    pub has_variants: bool,
}

/// 模型列表视图。
pub struct ModelListView<'a> {
    pub query: &'a str,
    pub focus: &'a FocusHandle,
    pub rows: &'a [ModelRowView<'a>],
}

/// 模型列表动作。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModelAction {
    Select(usize),
    ToggleFavorite(usize),
    CycleVariant(usize),
}

/// 渲染模型列表；搜索框按键交给 `on_search_key`。
pub fn render<F, K>(theme: &Theme, view: &ModelListView<'_>, on_action: F, on_search_key: K) -> Div
where
    F: Fn(ModelAction, &mut Window, &mut App) + Clone + 'static,
    K: Fn(&KeyDownEvent, &mut Window, &mut App) + 'static,
{
    let focus_for_click = view.focus.clone();
    let query_empty = view.query.is_empty();
    let text = if query_empty {
        "搜索模型"
    } else {
        view.query
    };

    let rows: Vec<_> = view
        .rows
        .iter()
        .enumerate()
        .map(|(index, row)| model_row(theme, row, index, &on_action))
        .collect();

    div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .p(px(12.))
        .bg(theme.colors.main_bg)
        .text_color(theme.colors.text_base)
        .child(
            div()
                .id("model-search")
                .h(px(30.))
                .px(px(8.))
                .flex()
                .items_center()
                .rounded(theme.layout.menu_item_radius)
                .border(px(1.))
                .border_color(theme.colors.hairline)
                .bg(theme.colors.raised_bg)
                .text_size(px(13.))
                .text_color(if query_empty {
                    theme.colors.text_muted
                } else {
                    theme.colors.text_base
                })
                .track_focus(view.focus)
                .on_key_down(on_search_key)
                .on_click(move |_, window, cx| {
                    window.focus(&focus_for_click, cx);
                })
                .child(text.to_owned()),
        )
        .child(
            div()
                .id("model-list")
                .flex()
                .flex_col()
                .gap(px(2.))
                .overflow_y_scroll()
                .when(rows.is_empty(), |el| {
                    el.child(
                        div()
                            .p(px(16.))
                            .text_size(px(12.))
                            .text_color(theme.colors.text_muted)
                            .child("没有匹配的模型"),
                    )
                })
                .children(rows),
        )
}

fn model_row<F>(
    theme: &Theme,
    row: &ModelRowView<'_>,
    index: usize,
    on_action: &F,
) -> Div
where
    F: Fn(ModelAction, &mut Window, &mut App) + Clone + 'static,
{
    let key = row.key.to_owned();
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.))
        .h(px(34.))
        .px(px(8.))
        .rounded(theme.layout.menu_item_radius)
        .when(row.selected, |el| el.bg(theme.colors.raised_bg))
        .hover(|style| style.bg(theme.colors.hover_bg))
        .child(
            div()
                .id(SharedString::from(format!("model-select-{}", row.key)))
                .flex_1()
                .min_w(px(0.))
                .flex()
                .flex_col()
                .cursor_pointer()
                .on_click(click(on_action, ModelAction::Select(index)))
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(theme.colors.text_base)
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(row.display_name.to_owned()),
                )
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(theme.colors.text_muted)
                        .child(row.provider_id.to_owned()),
                ),
        )
        .when_some(row.variant, |el, variant| {
            el.child(
                div()
                    .id(SharedString::from(format!("model-variant-{}", key)))
                    .h(px(22.))
                    .px(px(6.))
                    .flex()
                    .items_center()
                    .rounded(px(4.))
                    .bg(theme.colors.active_bg)
                    .text_size(px(11.))
                    .text_color(theme.colors.text_secondary)
                    .when(row.has_variants, |el| {
                        el.cursor_pointer().on_click(click(
                            on_action,
                            ModelAction::CycleVariant(index),
                        ))
                    })
                    .child(variant.to_owned()),
            )
        })
        .child(
            div()
                .id(SharedString::from(format!("model-favorite-{}", row.key)))
                .h(px(22.))
                .px(px(6.))
                .flex()
                .items_center()
                .rounded(px(4.))
                .text_size(px(11.))
                .text_color(if row.favorite {
                    theme.colors.accent
                } else {
                    theme.colors.text_muted
                })
                .cursor_pointer()
                .on_click(click(on_action, ModelAction::ToggleFavorite(index)))
                .child(if row.favorite { "已收藏" } else { "收藏" }),
        )
}

fn click<F>(
    on_action: &F,
    action: ModelAction,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static
where
    F: Fn(ModelAction, &mut Window, &mut App) + Clone + 'static,
{
    let handler = on_action.clone();
    move |_, window, cx| handler(action, window, cx)
}
