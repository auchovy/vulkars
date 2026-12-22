// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 探索页页头：标题、描述、搜索框、刷新按钮与插件/技能分段控件。

use gpui::prelude::*;
use gpui::{App, ClickEvent, Div, KeyDownEvent, Window, div, px};

use ui::module;
use ui::theme::Theme;
use ui::widgets;

use crate::explore::catalog::ExploreSection;

use super::{ExploreAction, ExploreView};

pub(crate) fn render<F, K, C>(
    theme: &Theme,
    view: &ExploreView<'_>,
    on_action: &F,
    on_search_key: K,
    on_search_click: C,
) -> Div
where
    F: Fn(ExploreAction, &mut Window, &mut App) + Clone + 'static,
    K: Fn(&KeyDownEvent, &mut Window, &mut App) + 'static,
    C: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    let actions = vec![
        module::search_field(
            theme,
            "explore-search",
            view.query,
            view.section.search_placeholder(),
            200.,
            view.search_focus,
            on_search_key,
            on_search_click,
        )
        .into_any_element(),
    ];

    div()
        .flex()
        .flex_col()
        .gap(px(16.))
        .child(module::wide_header(
            theme,
            "探索",
            Some(view.section.description()),
            actions,
        ))
        .child(tabs(theme, view.section, on_action))
}

fn tabs<F>(theme: &Theme, section: ExploreSection, on_action: &F) -> Div
where
    F: Fn(ExploreAction, &mut Window, &mut App) + Clone + 'static,
{
    let selected = match section {
        ExploreSection::Plugins => 0,
        ExploreSection::Skills => 1,
    };
    let handler = on_action.clone();
    let on_select = move |index: usize, window: &mut Window, cx: &mut App| {
        handler(ExploreAction::OpenTab(index), window, cx);
    };
    let labels = [
        ExploreSection::Plugins.label(),
        ExploreSection::Skills.label(),
    ];

    div().flex().child(widgets::segmented(
        theme,
        "explore-tabs",
        &labels,
        selected,
        on_select,
    ))
}
