// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 探索市场分组与条目卡片视觉组件。

use gpui::{
    AnyElement, App, ClickEvent, Div, FontWeight, SharedString, Stateful, Window, div,
    prelude::*, px,
};

use crate::theme::Theme;

use super::{ExploreAction, first_char, tone_color};

/// 市场列表视图；`groups` 为空时显示空态，文案由 `query` 是否为空决定。
pub struct MarketView<'a> {
    pub groups: Vec<GroupView<'a>>,
    pub query: &'a str,
}

/// 市场货架分组（已安装 / 可安装）。
pub struct GroupView<'a> {
    pub title: &'a str,
    pub sections: Vec<SectionView<'a>>,
}

/// 分组内的分类小节。
pub struct SectionView<'a> {
    pub title: &'a str,
    pub entries: Vec<EntryView<'a>>,
}

/// 条目卡片的投影数据。
pub struct EntryView<'a> {
    /// 条目稳定键，用于生成卡片元素 id。
    pub key: &'a str,
    pub name: &'a str,
    pub description: &'a str,
    pub source_label: &'a str,
    pub badge: Option<&'a str>,
    pub tone: usize,
    pub selected: bool,
    /// 点击时回传 [`ExploreAction::SelectEntry`] 的扁平下标。
    pub action: usize,
}

/// 渲染市场列表；列表为空时返回居中的空态提示。
pub fn render<F>(theme: &Theme, view: &MarketView<'_>, on_action: F) -> AnyElement
where
    F: Fn(ExploreAction, &mut Window, &mut App) + Clone + 'static,
{
    if view.groups.is_empty() {
        return div()
            .flex_1()
            .flex()
            .items_center()
            .justify_center()
            .p(px(24.))
            .text_size(px(13.))
            .text_color(theme.colors.text_muted)
            .child(if view.query.trim().is_empty() {
                "暂无内容"
            } else {
                "没有匹配的结果"
            })
            .into_any_element();
    }

    div()
        .id("explore-list")
        .flex_1()
        .min_w(px(0.))
        .min_h(px(0.))
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap(px(16.))
        .px(px(24.))
        .pb(px(24.))
        .children(
            view.groups
                .iter()
                .map(|group| group_view(theme, group, &on_action)),
        )
        .into_any_element()
}

fn group_view<F>(theme: &Theme, group: &GroupView<'_>, on_action: &F) -> Div
where
    F: Fn(ExploreAction, &mut Window, &mut App) + Clone + 'static,
{
    div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .child(
            div()
                .text_size(px(13.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.colors.text_secondary)
                .child(group.title.to_owned()),
        )
        .children(group.sections.iter().map(|section| {
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(theme.colors.text_muted)
                        .child(section.title.to_owned()),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(10.))
                        .children(
                            section
                                .entries
                                .iter()
                                .map(|entry| entry_card(theme, entry, on_action)),
                        ),
                )
        }))
}

fn entry_card<F>(theme: &Theme, entry: &EntryView<'_>, on_action: &F) -> Stateful<Div>
where
    F: Fn(ExploreAction, &mut Window, &mut App) + Clone + 'static,
{
    let handler = on_action.clone();
    let index = entry.action;
    let on_click = move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
        handler(ExploreAction::SelectEntry(index), window, cx);
    };

    div()
        .id(SharedString::from(format!("explore-card-{}", entry.key)))
        .w(px(260.))
        .flex()
        .flex_col()
        .gap(px(8.))
        .p(px(12.))
        .rounded(theme.layout.menu_item_radius)
        .border(px(1.))
        .border_color(if entry.selected {
            theme.colors.accent
        } else {
            theme.colors.hairline
        })
        .bg(if entry.selected {
            theme.colors.raised_bg
        } else {
            theme.colors.sidebar_bg
        })
        .cursor_pointer()
        .hover(|style| style.bg(theme.colors.hover_bg))
        .on_click(on_click)
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(10.))
                .child(
                    div()
                        .size(px(32.))
                        .flex_shrink_0()
                        .rounded(theme.layout.menu_item_radius)
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(tone_color(theme, entry.tone))
                        .text_color(theme.colors.main_bg)
                        .text_size(px(14.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(first_char(entry.name)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(
                            div()
                                .text_size(px(13.))
                                .font_weight(FontWeight::MEDIUM)
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .child(entry.name.to_owned()),
                        )
                        .child(
                            div()
                                .text_size(px(11.))
                                .text_color(theme.colors.text_muted)
                                .child(entry.source_label.to_owned()),
                        ),
                )
                .when_some(entry.badge, |el, badge| {
                    el.child(
                        div()
                            .flex_shrink_0()
                            .px(px(6.))
                            .py(px(2.))
                            .rounded(px(4.))
                            .bg(theme.colors.active_bg)
                            .text_size(px(11.))
                            .text_color(theme.colors.text_secondary)
                            .child(badge.to_owned()),
                    )
                }),
        )
        .child(
            div()
                .text_size(px(12.))
                .text_color(theme.colors.text_secondary)
                .overflow_hidden()
                .child(entry.description.to_owned()),
        )
}
