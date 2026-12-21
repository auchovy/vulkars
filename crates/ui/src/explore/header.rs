// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 探索页页头：标题、说明、区块 tab 与搜索框。

use gpui::{
    App, ClickEvent, Div, FocusHandle, FontWeight, KeyDownEvent, Stateful, Window, div,
    prelude::*, px,
};

use crate::theme::Theme;

use super::ExploreAction;

/// 探索页头视图数据；所有文本借用自调用方。
pub struct HeaderView<'a> {
    pub description: &'a str,
    pub tabs: &'a [TabView<'a>],
    pub query: &'a str,
    pub focus: &'a FocusHandle,
}

/// 单个区块 tab 的投影。
pub struct TabView<'a> {
    pub id: &'a str,
    pub label: &'a str,
    pub active: bool,
}

/// 渲染页头；tab 点击回传 [`ExploreAction::OpenTab`]，搜索框事件交给调用方。
pub fn render<F, K, C>(
    theme: &Theme,
    view: &HeaderView<'_>,
    on_action: F,
    on_search_key: K,
    on_search_click: C,
) -> Div
where
    F: Fn(ExploreAction, &mut Window, &mut App) + Clone + 'static,
    K: Fn(&KeyDownEvent, &mut Window, &mut App) + 'static,
    C: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    div()
        .flex_shrink_0()
        .flex()
        .flex_col()
        .gap(px(12.))
        .px(px(24.))
        .pt(px(20.))
        .pb(px(12.))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .child(
                            div()
                                .text_size(px(20.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child("探索"),
                        )
                        .child(
                            div()
                                .text_size(px(13.))
                                .text_color(theme.colors.text_secondary)
                                .child(view.description.to_owned()),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .children(view.tabs.iter().enumerate().map(|(index, tab)| {
                            tab_button(theme, tab, index, &on_action)
                        })),
                ),
        )
        .child(search_box(
            theme,
            view.query,
            view.focus,
            on_search_key,
            on_search_click,
        ))
}

fn tab_button<F>(theme: &Theme, tab: &TabView<'_>, index: usize, on_action: &F) -> Stateful<Div>
where
    F: Fn(ExploreAction, &mut Window, &mut App) + Clone + 'static,
{
    let handler = on_action.clone();
    let on_click = move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
        handler(ExploreAction::OpenTab(index), window, cx);
    };

    div()
        .id(tab.id.to_owned())
        .h(px(28.))
        .px(px(12.))
        .flex()
        .items_center()
        .rounded(theme.layout.menu_item_radius)
        .text_size(px(13.))
        .text_color(if tab.active {
            theme.colors.text_base
        } else {
            theme.colors.text_secondary
        })
        .when(tab.active, |el| el.bg(theme.colors.raised_bg))
        .when(!tab.active, |el| {
            el.cursor_pointer()
                .hover(|style| style.bg(theme.colors.hover_bg))
                .on_click(on_click)
        })
        .child(tab.label.to_owned())
}

fn search_box<K, C>(
    theme: &Theme,
    query: &str,
    focus: &FocusHandle,
    on_key: K,
    on_click: C,
) -> Stateful<Div>
where
    K: Fn(&KeyDownEvent, &mut Window, &mut App) + 'static,
    C: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    let placeholder = if query.is_empty() {
        "搜索…".to_string()
    } else {
        query.to_string()
    };

    div()
        .id("explore-search")
        .h(px(32.))
        .w_full()
        .flex()
        .items_center()
        .gap(px(8.))
        .px(px(10.))
        .rounded(theme.layout.menu_item_radius)
        .border(px(1.))
        .border_color(theme.colors.hairline)
        .bg(theme.colors.raised_bg)
        .text_size(px(13.))
        .text_color(if query.is_empty() {
            theme.colors.text_muted
        } else {
            theme.colors.text_base
        })
        .track_focus(focus)
        .on_key_down(on_key)
        .on_click(on_click)
        .child("搜索")
        .child(placeholder)
}
