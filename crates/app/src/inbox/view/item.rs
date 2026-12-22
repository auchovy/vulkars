// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 收件箱事项卡片：图标块、标题、元信息与内联展开的详情。

use gpui::{App, Div, Window, prelude::*};

use ui::icons::Icon;
use ui::module::{self, Tone};
use ui::theme::Theme;

use super::detail;
use super::time::relative_time;
use super::{InboxAction, click};

/// 条目状态，决定图标的强调色与已决定状态的展示。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InboxItemStatus {
    Pending,
    Done,
    Failed,
}

impl InboxItemStatus {
    pub(crate) fn tone(self) -> Tone {
        match self {
            Self::Done => Tone::Success,
            Self::Failed => Tone::Danger,
            Self::Pending => Tone::Warning,
        }
    }
}

/// 条目种类，决定图标形状与内联展开后的可执行动作。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InboxItemKind {
    Question,
    Approval,
    Failure,
    Output,
    Result,
}

impl InboxItemKind {
    pub(crate) fn icon(self) -> Icon {
        match self {
            Self::Question => Icon::Bubble5,
            Self::Approval => Icon::NewCheck,
            Self::Failure => Icon::OutlineHexagonalWarning,
            Self::Output => Icon::Terminal,
            Self::Result => Icon::FileDocument,
        }
    }
}

/// 一条标签与值的事实行数据。
pub struct InboxFactView<'a> {
    pub label: &'a str,
    pub value: &'a str,
}

/// 处理记录卡片数据。
pub struct InboxResolutionView<'a> {
    pub decision_label: &'a str,
    pub at: i64,
    pub answers: &'a [InboxFactView<'a>],
}

/// 选中事项展开后展示的详情数据。
pub struct InboxDetailItemView<'a> {
    pub kind: InboxItemKind,
    pub status: InboxItemStatus,
    pub summary: &'a str,
    pub source_label: &'a str,
    pub created_at: i64,
    pub resolution: Option<InboxResolutionView<'a>>,
    pub can_delete_history: bool,
}

/// 卡片中事项的只读数据。
pub struct InboxItemView<'a> {
    /// 事项稳定键，用于行元素 id。
    pub key: &'a str,
    pub title: &'a str,
    pub source_label: &'a str,
    pub created_at: i64,
    pub status: InboxItemStatus,
    pub status_label: &'a str,
    pub expanded: bool,
    pub unread: bool,
    pub detail: InboxDetailItemView<'a>,
}

pub(crate) fn render<F>(
    theme: &Theme,
    item: &InboxItemView<'_>,
    index: usize,
    now: i64,
    on_action: &F,
) -> Div
where
    F: Fn(InboxAction, &mut Window, &mut App) + Clone + 'static,
{
    let open = item.expanded;
    let glyph = module::glyph(theme, item.detail.kind.icon(), Some(item.status.tone()));
    let mut meta = vec![
        module::meta_text(theme, item.source_label).into_any_element(),
        module::meta_sep(theme).into_any_element(),
        module::meta_text(theme, relative_time(item.created_at, now)).into_any_element(),
        module::meta_sep(theme).into_any_element(),
        module::meta_text(theme, item.status_label).into_any_element(),
    ];
    if item.unread {
        meta.push(module::dot(theme, Tone::Accent).into_any_element());
    }
    let head = module::card_head(
        theme,
        Some(glyph),
        item.title,
        meta,
        Some(module::trail(theme, open)),
    );

    module::card(theme, open)
        .child(module::card_trigger(
            theme,
            format!("inbox-item-{}", item.key),
            click(on_action, InboxAction::SelectItem(index)),
            head.into_any_element(),
        ))
        .when(open, |el| {
            el.child(detail::render(theme, item, now, on_action))
        })
}
