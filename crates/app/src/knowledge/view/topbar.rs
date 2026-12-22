// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 知识库顶部横条：面包屑 / 返回、下划线搜索框与操作按钮。

use gpui::prelude::*;
use gpui::{AnyElement, App, ClickEvent, Div, KeyDownEvent, Window};

use ui::icons::Icon;
use ui::module;
use ui::theme::Theme;

use crate::knowledge::workspace::WorkspaceView;

use super::{KnowledgeAction, KnowledgeView, click};

pub(crate) fn render<F, K, C>(
    theme: &Theme,
    view: &KnowledgeView<'_>,
    on_action: &F,
    on_library_key: K,
    on_library_click: C,
) -> Div
where
    F: Fn(KnowledgeAction, &mut Window, &mut App) + Clone + 'static,
    K: Fn(&KeyDownEvent, &mut Window, &mut App) + 'static,
    C: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    let mut left: Vec<AnyElement> = Vec::new();
    if view.view != WorkspaceView::Libraries {
        left.push(
            module::back(
                theme,
                "kb-back",
                "返回书架",
                click(on_action, KnowledgeAction::Back),
            )
            .into_any_element(),
        );
    }
    left.push(module::crumb(theme, "知识库", view.crumb).into_any_element());

    let mut right: Vec<AnyElement> = Vec::new();
    if view.view != WorkspaceView::Search {
        right.push(
            module::line_search(
                theme,
                "kb-library-search",
                view.library_query,
                "搜索知识库",
                168.,
                view.search_focus,
                on_library_key,
                on_library_click,
            )
            .into_any_element(),
        );
    }
    if view.view != WorkspaceView::Search {
        right.push(
            module::neutral_button(
                theme,
                "kb-open-search",
                "搜索知识",
                None,
                false,
                click(on_action, KnowledgeAction::OpenSearch),
            )
            .into_any_element(),
        );
    }
    right.push(
        module::primary_button(
            theme,
            "kb-new-library",
            "新建知识库",
            Some(Icon::NewPlus),
            true,
            |_, _, _| {},
        )
        .into_any_element(),
    );

    module::topbar(theme, left, right)
}
