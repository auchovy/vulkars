// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 收件箱内联详情：摘要、来源/收到时间、处理记录卡片与动作行。

use gpui::{AnyElement, App, Div, Window, prelude::*};

use ui::module;
use ui::theme::Theme;

use super::item::{InboxDetailItemView, InboxItemKind, InboxItemStatus, InboxItemView};
use super::time::{format_time, relative_time};
use super::{InboxAction, InboxDecisionKind, click};

pub(crate) fn render<F>(theme: &Theme, item: &InboxItemView<'_>, now: i64, on_action: &F) -> Div
where
    F: Fn(InboxAction, &mut Window, &mut App) + Clone + 'static,
{
    let detail = &item.detail;
    let mut body = module::card_body();

    if !detail.summary.trim().is_empty() {
        body = body.child(module::body_text(theme, detail.summary));
    }

    body = body.child(module::fact_stack(vec![
        module::fact_row(theme, "来源", detail.source_label).into_any_element(),
        module::fact_row(theme, "收到时间", format_time(detail.created_at)).into_any_element(),
    ]));

    if let Some(resolution) = &detail.resolution {
        let mut card = module::note_card(theme).child(module::split_row(
            module::strong_text(theme, resolution.decision_label).into_any_element(),
            module::hint(theme, relative_time(resolution.at, now)).into_any_element(),
        ));
        for answer in resolution.answers {
            card = card.child(module::fact_row(theme, answer.label, answer.value));
        }
        body = body.child(card);
    } else if detail.status == InboxItemStatus::Done {
        body = body.child(module::hint(theme, "已处理"));
    }

    if detail.resolution.is_none() {
        body = body.child(action_row(theme, detail, on_action));
    }

    if detail.can_delete_history {
        body = body.child(module::ghost_button(
            theme,
            "inbox-delete",
            "从历史中删除",
            None,
            false,
            click(on_action, InboxAction::DeleteSelected),
        ));
    }

    body
}

fn action_row<F>(theme: &Theme, item: &InboxDetailItemView<'_>, on_action: &F) -> Div
where
    F: Fn(InboxAction, &mut Window, &mut App) + Clone + 'static,
{
    let mut buttons: Vec<AnyElement> = Vec::new();
    match item.kind {
        InboxItemKind::Approval => {
            buttons.push(
                module::neutral_button(
                    theme,
                    "inbox-open",
                    "打开",
                    None,
                    false,
                    click(on_action, InboxAction::OpenSelected),
                )
                .into_any_element(),
            );
            buttons.push(
                module::neutral_button(
                    theme,
                    "inbox-reject",
                    "拒绝",
                    None,
                    false,
                    click(
                        on_action,
                        InboxAction::ResolveSelected(InboxDecisionKind::Reject),
                    ),
                )
                .into_any_element(),
            );
            buttons.push(
                module::neutral_button(
                    theme,
                    "inbox-always",
                    "始终允许",
                    None,
                    false,
                    click(
                        on_action,
                        InboxAction::ResolveSelected(InboxDecisionKind::Always),
                    ),
                )
                .into_any_element(),
            );
            buttons.push(
                module::primary_button(
                    theme,
                    "inbox-approve",
                    "批准本次",
                    None,
                    false,
                    click(
                        on_action,
                        InboxAction::ResolveSelected(InboxDecisionKind::Once),
                    ),
                )
                .into_any_element(),
            );
        }
        InboxItemKind::Question => {
            buttons.push(
                module::neutral_button(
                    theme,
                    "inbox-later",
                    "稍后处理",
                    None,
                    false,
                    click(on_action, InboxAction::MarkSelectedSeen),
                )
                .into_any_element(),
            );
            buttons.push(
                module::neutral_button(
                    theme,
                    "inbox-open",
                    "打开",
                    None,
                    false,
                    click(on_action, InboxAction::OpenSelected),
                )
                .into_any_element(),
            );
        }
        InboxItemKind::Failure | InboxItemKind::Output => {
            buttons.push(
                module::neutral_button(
                    theme,
                    "inbox-dismiss",
                    "忽略",
                    None,
                    false,
                    click(
                        on_action,
                        InboxAction::ResolveSelected(InboxDecisionKind::Dismissed),
                    ),
                )
                .into_any_element(),
            );
            buttons.push(
                module::primary_button(
                    theme,
                    "inbox-open",
                    "打开",
                    None,
                    false,
                    click(on_action, InboxAction::OpenSelected),
                )
                .into_any_element(),
            );
        }
        InboxItemKind::Result => {
            buttons.push(
                module::neutral_button(
                    theme,
                    "inbox-mark-read",
                    "标记已读",
                    None,
                    false,
                    click(on_action, InboxAction::MarkSelectedSeen),
                )
                .into_any_element(),
            );
            buttons.push(
                module::primary_button(
                    theme,
                    "inbox-open",
                    "打开",
                    None,
                    false,
                    click(on_action, InboxAction::OpenSelected),
                )
                .into_any_element(),
            );
        }
    }
    module::action_row(buttons)
}
