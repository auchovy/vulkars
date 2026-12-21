// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 输入区补全下拉视觉组件：斜杠命令、提及上下文与历史记录。

use gpui::{
    App, ClickEvent, Div, Stateful, Window, div, prelude::*, px,
};

use crate::theme::Theme;
use crate::widgets;

/// 补全项类别，决定图标字形与颜色。
#[derive(Clone, Copy)]
pub enum SuggestionEntryKind {
    Command,
    File,
    Session,
    History,
}

/// 一条补全项的视图数据。
pub struct SuggestionEntry<'a> {
    pub id: &'a str,
    pub kind: SuggestionEntryKind,
    pub label: &'a str,
    pub description: &'a str,
}

/// 面板标题对应的补全分组。
pub enum SuggestionGroup {
    Command,
    Mention,
    History,
}

/// 补全下拉的视图数据；`active` 为当前高亮项下标。
pub struct SuggestionsView<'a> {
    pub group: SuggestionGroup,
    pub active: Option<usize>,
    pub items: &'a [SuggestionEntry<'a>],
}

/// 渲染补全下拉；没有匹配项时返回 `None`。
pub fn render(
    theme: &Theme,
    view: &SuggestionsView<'_>,
    on_pick: impl Fn(&str, &ClickEvent, &mut Window, &mut App) + Clone + 'static,
) -> Option<Stateful<Div>> {
    if view.items.is_empty() {
        return None;
    }
    let rows = view
        .items
        .iter()
        .enumerate()
        .map(|(index, item)| {
            let id = item.id.to_owned();
            let handler = on_pick.clone();
            widgets::suggestion_row(
                theme,
                format!("composer-suggestion-{}", item.id),
                kind_glyph(item.kind),
                kind_color(theme, item.kind),
                item.label,
                item.description,
                Some(index) == view.active,
                move |event, window, cx| handler(&id, event, window, cx),
            )
        })
        .collect::<Vec<_>>();
    Some(
        div()
            .id("composer-suggestions")
            .w_full()
            .flex()
            .flex_col()
            .gap_1()
            .p_1()
            .rounded(px(12.))
            .bg(theme.colors.menu_bg)
            .border(px(1.))
            .border_color(theme.colors.border_base)
            .shadow(theme.menu_shadow())
            .child(header(theme, &view.group, view.items.len()))
            .children(rows),
    )
}

fn header(theme: &Theme, group: &SuggestionGroup, count: usize) -> Div {
    let title = match group {
        SuggestionGroup::Command => "斜杠命令",
        SuggestionGroup::Mention => "提及上下文",
        SuggestionGroup::History => "历史记录",
    };
    div()
        .h(px(24.))
        .px(px(8.))
        .flex()
        .items_center()
        .justify_between()
        .text_size(px(11.))
        .line_height(px(16.))
        .text_color(theme.colors.text_muted)
        .child(title)
        .child(format!("{count} 项"))
}

fn kind_glyph(kind: SuggestionEntryKind) -> &'static str {
    match kind {
        SuggestionEntryKind::Command => "/",
        SuggestionEntryKind::File => "@",
        SuggestionEntryKind::Session => "#",
        SuggestionEntryKind::History => "↺",
    }
}

fn kind_color(theme: &Theme, kind: SuggestionEntryKind) -> gpui::Rgba {
    match kind {
        SuggestionEntryKind::Command => theme.colors.accent,
        SuggestionEntryKind::File | SuggestionEntryKind::Session => {
            theme.colors.text_secondary
        }
        SuggestionEntryKind::History => theme.colors.text_muted,
    }
}
