// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 探索市场列表：已安装/可安装分组、分类小节与两列条目行。

use gpui::prelude::*;
use gpui::{AnyElement, App, Div, FontWeight, Stateful, Window, div, px};

use ui::icons::Icon;
use crate::module;
use theme::{Theme, ui_rem};

use crate::explore::catalog::{ExploreSection, MarketEntry, MarketGroup, MarketSection};

use super::{ExploreAction, ExploreView, click};

/// 市场分组列表；无条目时展示居中空态。
pub(crate) fn render<F>(theme: &Theme, view: &ExploreView<'_>, on_action: &F) -> Div
where
    F: Fn(ExploreAction, &mut Window, &mut App) + Clone + 'static,
{
    if view.groups.is_empty() {
        let query = view.query.trim();
        let title = if query.is_empty() {
            "暂无市场目录"
        } else {
            match view.section {
                ExploreSection::Plugins => "没有匹配的插件",
                ExploreSection::Skills => "没有匹配的技能",
            }
        };
        let hint = if query.is_empty() {
            "服务端目录接口接入后，插件和技能会显示在这里。"
        } else {
            "换个更短的关键词，或清除筛选条件。"
        };
        return div().mt(px(12.)).child(module::empty(
            theme,
            Icon::NewMagnifyingGlass,
            title,
            hint,
        ));
    }

    let mut index = 0usize;
    let groups: Vec<AnyElement> = view
        .groups
        .iter()
        .enumerate()
        .map(|(order, group)| {
            let content = group_card(theme, group, &mut index, on_action);
            div()
                .when(order > 0, |el| el.mt(px(36.)))
                .child(content)
                .into_any_element()
        })
        .collect();

    div().mt(px(12.)).flex().flex_col().children(groups)
}

fn group_card<F>(theme: &Theme, group: &MarketGroup, index: &mut usize, on_action: &F) -> Div
where
    F: Fn(ExploreAction, &mut Window, &mut App) + Clone + 'static,
{
    let sections: Vec<AnyElement> = group
        .sections
        .iter()
        .enumerate()
        .map(|(order, section)| {
            section_view(theme, section, order > 0, index, on_action).into_any_element()
        })
        .collect();

    div()
        .flex()
        .flex_col()
        .child(module::wide_group_header(theme, &group.title))
        .children(sections)
}

fn section_view<F>(
    theme: &Theme,
    section: &MarketSection,
    spaced: bool,
    index: &mut usize,
    on_action: &F,
) -> Div
where
    F: Fn(ExploreAction, &mut Window, &mut App) + Clone + 'static,
{
    let rows = rows(theme, &section.entries, index, on_action);

    div()
        .when(spaced, |el| el.mt(px(24.)))
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(module::section_title(theme, &section.title))
        .child(rows)
}

fn rows<F>(theme: &Theme, entries: &[MarketEntry], index: &mut usize, on_action: &F) -> Div
where
    F: Fn(ExploreAction, &mut Window, &mut App) + Clone + 'static,
{
    let rows: Vec<AnyElement> = entries
        .chunks(2)
        .map(|chunk| {
            let mut cells = Vec::with_capacity(2);
            for entry in chunk {
                let current = *index;
                *index += 1;
                cells.push(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .child(entry_row(theme, entry, current, on_action))
                        .into_any_element(),
                );
            }
            if chunk.len() == 1 {
                cells.push(div().flex_1().into_any_element());
            }
            div().flex().gap(px(44.)).children(cells).into_any_element()
        })
        .collect();

    div().flex().flex_col().children(rows)
}

fn entry_row<F>(theme: &Theme, entry: &MarketEntry, index: usize, on_action: &F) -> Stateful<Div>
where
    F: Fn(ExploreAction, &mut Window, &mut App) + Clone + 'static,
{
    div()
        .id(format!("explore-entry-{}", entry.key))
        .h(px(60.))
        .px(px(10.))
        .flex()
        .items_center()
        .gap(px(12.))
        .rounded(px(8.))
        .hover(|style| style.bg(theme.colors.overlay_hover))
        .on_click(click(on_action, ExploreAction::SelectEntry(index)))
        .child(tile(theme, entry))
        .child(copy(theme, entry))
        .child(act(theme, entry))
}

fn tile(theme: &Theme, entry: &MarketEntry) -> Div {
    div()
        .size(px(40.))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(6.))
        .bg(theme.colors.brand_tone[entry.tone % 8])
        .text_size(ui_rem(16.))
        .line_height(ui_rem(20.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme.colors.on_accent)
        .child(first_char(&entry.name))
}

fn copy(theme: &Theme, entry: &MarketEntry) -> Div {
    let description_color = if entry.failed {
        theme.colors.danger
    } else {
        theme.colors.text_muted
    };

    div()
        .flex_1()
        .min_w(px(0.))
        .flex()
        .flex_col()
        .gap(px(2.))
        .child(
            div()
                .flex()
                .min_w(px(0.))
                .items_center()
                .gap(px(6.))
                .child(
                    div()
                        .min_w(px(0.))
                        .truncate()
                        .text_size(ui_rem(14.))
                        .line_height(ui_rem(20.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.colors.text_base)
                        .child(entry.name.clone()),
                )
                .when_some(entry.badge.as_deref(), |el, badge| {
                    el.child(module::tag(theme, badge))
                }),
        )
        .child(
            div()
                .truncate()
                .text_size(ui_rem(13.))
                .line_height(ui_rem(20.))
                .text_color(description_color)
                .child(entry.description.clone()),
        )
}

fn act(theme: &Theme, entry: &MarketEntry) -> Div {
    let icon = if entry.install_label.is_some() {
        Icon::NewPlus
    } else {
        Icon::NewCheck
    };
    div()
        .size(px(26.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .child(icon.view(16., theme.colors.icon_faint))
}

fn first_char(value: &str) -> String {
    value
        .chars()
        .next()
        .map(|ch| ch.to_string())
        .unwrap_or_else(|| "?".to_string())
}
