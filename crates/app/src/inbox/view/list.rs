// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 收件箱内容：状态分组标题、事项卡片与空态。

use gpui::{AnyElement, App, ClickEvent, Div, Window, prelude::*};

use ui::icons::Icon;
use ui::module;
use ui::theme::Theme;

use super::item::{self, InboxItemView};
use super::{InboxAction, InboxView};

/// 列表空态的三种文案。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InboxEmptyView {
    /// 正在加载且尚无事项。
    Loading,
    /// 加载完成但没有事项。
    NoItems,
    /// 有事项但没有匹配筛选或搜索词。
    NoMatches,
}

impl InboxEmptyView {
    pub(crate) fn copy(self) -> (&'static str, &'static str) {
        match self {
            Self::Loading => ("正在加载收件箱…", "连接服务端后显示待处理事项。"),
            Self::NoItems => (
                "暂时没有需要处理的事项",
                "定时任务的产出、失败和权限请求会出现在这里。",
            ),
            Self::NoMatches => ("没有匹配的事项", "换一个筛选或搜索词，查看其他事项。"),
        }
    }
}

/// 分组头数据。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InboxGroupHeaderView<'a> {
    pub title: &'a str,
    pub count: usize,
    /// 可折叠分组点击后触发 [`InboxAction::ToggleDone`]。
    pub collapsible: bool,
    pub expanded: bool,
}

/// 一组事项卡片：分组头与可见卡片。
pub struct InboxGroupView<'a> {
    pub header: InboxGroupHeaderView<'a>,
    pub items: &'a [InboxItemView<'a>],
}

pub(crate) fn render<F>(theme: &Theme, view: &InboxView<'_>, on_action: &F) -> Div
where
    F: Fn(InboxAction, &mut Window, &mut App) + Clone + 'static,
{
    if let Some(empty) = view.empty {
        let (title, hint) = empty.copy();
        return module::empty(theme, Icon::RailInbox, title, hint);
    }

    let mut groups: Vec<AnyElement> = Vec::new();
    let mut index = 0usize;
    for group in view.groups {
        let header = group.header;
        let toggle: Option<Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>> = if header.collapsible
        {
            let handler = on_action.clone();
            Some(Box::new(move |_, window, cx| {
                handler(InboxAction::ToggleDone, window, cx)
            }))
        } else {
            None
        };
        let expanded = header.collapsible.then_some(header.expanded);
        let title = module::group_header(
            theme,
            format!("inbox-group-{}", header.title),
            header.title,
            Some(header.count),
            expanded,
            toggle,
        );
        let cards: Vec<AnyElement> = group
            .items
            .iter()
            .map(|item| {
                let card = item::render(theme, item, index, view.now, on_action);
                index += 1;
                card.into_any_element()
            })
            .collect();
        groups.push(
            module::group(vec![
                title.into_any_element(),
                module::card_stack(cards).into_any_element(),
            ])
            .into_any_element(),
        );
    }

    module::group_stack(groups)
}
