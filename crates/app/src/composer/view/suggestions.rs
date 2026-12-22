// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 输入区补全下拉视觉组件：斜杠命令、提及上下文与历史记录。
//!
//! 与其它输入区弹层共用 12px 圆角、菜单底色、发丝描边与悬浮阴影；
//! 列表超出上限时在面板内部滚动，空结果保留面板并展示“没有匹配项”。

use gpui::{App, ClickEvent, Div, ScrollHandle, Stateful, Window, div, prelude::*, px};

use theme::Theme;
use ui::widgets;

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
#[derive(Clone, Copy, PartialEq, Eq)]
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

/// 列表可视高度上限；加上标题与键位提示后整体不超过约 320px。
const LIST_MAX_HEIGHT: f32 = 240.;
const EMPTY_LABEL: &str = "没有匹配项";

/// 渲染补全下拉；空结果时保留容器展示空态。
pub fn render(
    theme: &Theme,
    view: &SuggestionsView<'_>,
    scroll: &ScrollHandle,
    on_pick: impl Fn(&str, &ClickEvent, &mut Window, &mut App) + Clone + 'static,
) -> Option<Stateful<Div>> {
    let mut panel = div()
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
        .child(header(theme, view.group, view.items.len()));
    if view.items.is_empty() {
        panel = panel.child(
            div()
                .h(px(30.))
                .px(px(8.))
                .flex()
                .items_center()
                .text_size(px(13.))
                .line_height(px(20.))
                .text_color(theme.colors.text_muted)
                .child(EMPTY_LABEL),
        );
    } else {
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
                .flex_shrink_0()
            })
            .collect::<Vec<_>>();
        panel = panel.child(
            div()
                .id("composer-suggestion-list")
                .w_full()
                .flex()
                .flex_col()
                .max_h(px(LIST_MAX_HEIGHT))
                .overflow_y_scroll()
                .track_scroll(scroll)
                .children(rows),
        );
    }
    Some(panel.child(footer_hint(theme, view.group)))
}

fn header(theme: &Theme, group: SuggestionGroup, count: usize) -> Div {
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

fn footer_hint(theme: &Theme, group: SuggestionGroup) -> Div {
    let hint = match group {
        SuggestionGroup::History => "↑↓ 选择 · Enter 确认 · Tab 关闭",
        SuggestionGroup::Command | SuggestionGroup::Mention => "↑↓ 选择 · Enter 确认 · Esc 关闭",
    };
    div()
        .h(px(16.))
        .px(px(8.))
        .flex()
        .items_center()
        .text_size(px(11.))
        .line_height(px(16.))
        .text_color(theme.colors.text_muted)
        .child(hint)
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
        SuggestionEntryKind::File | SuggestionEntryKind::Session => theme.colors.text_secondary,
        SuggestionEntryKind::History => theme.colors.text_muted,
    }
}
