// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 收件箱页头：标题、待处理计数、搜索与全部标记已读。

use gpui::{App, Div, KeyDownEvent, Window, div, prelude::*, px};

use crate::module;
use theme::Theme;
use ui::icons::Icon;
use ui::widgets::{TextInputView, search_text_input};

use super::{InboxAction, InboxView, click};

pub(crate) fn render<F, K>(
    theme: &Theme,
    view: &InboxView<'_>,
    on_action: &F,
    on_search_key: K,
) -> Div
where
    F: Fn(InboxAction, &mut Window, &mut App) + Clone + 'static,
    K: Fn(&KeyDownEvent, &mut Window, &mut App) -> bool + 'static,
{
    let count = (view.pending_count > 0).then(|| format!("{} 项待处理", view.pending_count));
    let mut actions = Vec::new();
    if view.search_open {
        let input = search_text_input(
            theme,
            &TextInputView {
                id: "inbox-search",
                value: view.query,
                placeholder: "搜索收件箱",
                focus: view.search_focus,
                masked: false,
                invalid: false,
                state: view.search_state,
            },
            view.entity.clone(),
            on_search_key,
        );
        actions.push(
            div()
                .w(px(220.))
                .flex_shrink_0()
                .child(input)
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
