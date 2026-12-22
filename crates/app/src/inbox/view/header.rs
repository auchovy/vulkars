// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 收件箱页头：标题、待处理计数、搜索与全部标记已读。

use gpui::{App, ClickEvent, Div, KeyDownEvent, Window, prelude::*};

use ui::icons::Icon;
use ui::module;
use ui::theme::Theme;

use super::{InboxAction, InboxView, click};

pub(crate) fn render<F, K, C>(
    theme: &Theme,
    view: &InboxView<'_>,
    on_action: &F,
    on_search_key: K,
    on_search_click: C,
) -> Div
where
    F: Fn(InboxAction, &mut Window, &mut App) + Clone + 'static,
    K: Fn(&KeyDownEvent, &mut Window, &mut App) + 'static,
    C: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    let count = (view.pending_count > 0).then(|| format!("{} 项待处理", view.pending_count));
    let mut actions = Vec::new();
    if view.search_open {
        actions.push(
            module::search_field(
                theme,
                "inbox-search",
                view.query,
                "搜索收件箱",
                220.,
                view.search_focus,
                on_search_key,
                on_search_click,
            )
            .into_any_element(),
        );
    } else {
        actions.push(
            module::icon_action(
                theme,
                "inbox-search-toggle",
                Icon::NewMagnifyingGlass,
                click(on_action, InboxAction::ToggleSearch),
            )
            .into_any_element(),
        );
    }
    actions.push(
        module::neutral_button(
            theme,
            "inbox-mark-all",
            "全部标记已读",
            None,
            view.unread_count == 0,
            click(on_action, InboxAction::MarkAllSeen),
        )
        .into_any_element(),
    );

    module::header(theme, "收件箱", count, None, actions)
}
