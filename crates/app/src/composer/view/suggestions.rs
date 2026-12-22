// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 输入区补全浮层：斜杠命令、提及上下文与历史记录。
//!
//! 对应 Electron `ComposerEditorPopover`：单行紧凑列表，12px 圆角、
//! `menu_bg` 底色、发丝描边与悬浮阴影；弹出时 150ms ease-out 淡入。
//! 面板由输入区以绝对定位挂在上方，不参与输入卡片布局。

use std::time::Duration;

use gpui::{
    Animation, AnimationExt, AnyElement, App, ClickEvent, IntoElement, ScrollHandle, Window, div,
    ease_out_quint, prelude::*, px,
};

use theme::{Theme, ui_rem};
use ui::icons::Icon;
use ui::widgets;

/// 补全项类别，决定图标。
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

/// 补全浮层的视图数据；`active` 为当前高亮项下标。
pub struct SuggestionsView<'a> {
    pub active: Option<usize>,
    pub items: &'a [SuggestionEntry<'a>],
}

/// 面板内边距 4px；列表上限 312px，加内边距后整体不超过 320px。
const PANEL_PADDING: f32 = 4.;
const LIST_MAX_HEIGHT: f32 = 312.;
const ROW_HEIGHT: f32 = 30.;
const POPUP_DURATION_MS: u64 = 150;
const EMPTY_LABEL: &str = "没有匹配项";

/// 渲染补全浮层；空结果时保留面板并展示“没有匹配项”。
pub fn render(
    theme: &Theme,
    view: &SuggestionsView<'_>,
    serial: usize,
    scroll: &ScrollHandle,
    on_pick: impl Fn(&str, &ClickEvent, &mut Window, &mut App) + Clone + 'static,
) -> Option<AnyElement> {
    let mut panel = widgets::floating(theme, "composer-suggestions")
        .w_full()
        .p(px(PANEL_PADDING))
        .flex()
        .flex_col();
    if view.items.is_empty() {
        panel = panel.child(
            div()
                .h(px(ROW_HEIGHT))
                .px(px(8.))
                .flex()
                .items_center()
                .text_size(ui_rem(13.))
                .line_height(ui_rem(20.))
                .text_color(theme.colors.text_muted)
                .child(EMPTY_LABEL),
        );
    } else {
        let rows = view.items.iter().enumerate().map(|(index, item)| {
            let id = item.id.to_owned();
            let handler = on_pick.clone();
            widgets::suggestion_row(
                theme,
                format!("composer-suggestion-{}", item.id),
                entry_icon(theme, item.kind),
                item.label,
                item.description,
                Some(index) == view.active,
                move |event, window, cx| handler(&id, event, window, cx),
            )
        });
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
    Some(
        panel
            .with_animation(
                ("composer-suggestions", serial),
                Animation::new(Duration::from_millis(POPUP_DURATION_MS))
                    .with_easing(ease_out_quint()),
                |el, progress| el.opacity(progress),
            )
            .into_any_element(),
    )
}

fn entry_icon(theme: &Theme, kind: SuggestionEntryKind) -> Option<AnyElement> {
    let icon = match kind {
        SuggestionEntryKind::Command => Icon::CodeSlash,
        SuggestionEntryKind::File => Icon::FileDocument,
        SuggestionEntryKind::Session => Icon::SpeechBubble,
        SuggestionEntryKind::History => return None,
    };
    Some(icon.view(16., theme.colors.text_muted).into_any_element())
}
