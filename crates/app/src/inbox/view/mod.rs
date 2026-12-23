// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 收件箱融合页布局：单栏页头、状态分组与内联展开的事项卡片。
//! 对应 Electron `packages/app/src/inbox/{route,detail}.tsx`。
//!
//! 只负责视图数据与布局组合，使用 `crate::module` 的通用融合页组件；
//! 状态、查询、展开项与动作映射由 [`super::screen`] 负责。

mod detail;
mod header;
mod item;
mod list;

use gpui::{
    AnyElement, App, ClickEvent, Div, Entity, FocusHandle, KeyDownEvent, Window, prelude::*,
};

use ui::widgets::{self, TextInputState};

use crate::module;
use theme::Theme;

use super::model::{INBOX_FILTERS, InboxFilter};
use super::screen::Screen;

pub use item::{
    InboxDetailItemView, InboxFactView, InboxItemKind, InboxItemStatus, InboxItemView,
    InboxResolutionView,
};
pub use list::{InboxEmptyView, InboxGroupHeaderView, InboxGroupView};

/// 详情面板解决动作对应的决定。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InboxDecisionKind {
    Once,
    Always,
    Reject,
    Dismissed,
}

/// 收件箱交互动作；只携带索引，避免闭包捕获字符串。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InboxAction {
    /// 展开或收起页头搜索框。
    ToggleSearch,
    /// 切换列表筛选。
    SetFilter(InboxFilter),
    /// 展开或折叠可见列表中的第若干条事项。
    SelectItem(usize),
    /// 展开或折叠已完成分组。
    ToggleDone,
    MarkAllSeen,
    OpenSelected,
    MarkSelectedSeen,
    ResolveSelected(InboxDecisionKind),
    DeleteSelected,
}

/// 收件箱屏幕视图数据；所有文本与切片都借用自调用方模型。
pub struct InboxView<'a> {
    /// 渲染时刻的毫秒时间戳，用于相对时间文案。
    pub now: i64,
    pub pending_count: usize,
    pub unread_count: usize,
    pub query: &'a str,
    pub search_open: bool,
    pub search_focus: &'a FocusHandle,
    pub search_state: &'a TextInputState,
    pub entity: Entity<Screen>,
    pub filter: InboxFilter,
    pub groups: &'a [InboxGroupView<'a>],
    pub empty: Option<InboxEmptyView>,
}

/// 渲染可交互收件箱屏幕；`on_action` 在点击时收到动作，事件边界只持有
/// 它捕获的轻量实体或小 id。搜索框的按键与输入法接入交给调用方。
pub fn render<F, K>(theme: &Theme, view: &InboxView<'_>, on_action: F, on_search_key: K) -> Div
where
    F: Fn(InboxAction, &mut Window, &mut App) + Clone + 'static,
    K: Fn(&KeyDownEvent, &mut Window, &mut App) -> bool + 'static,
{
    let header = header::render(theme, view, &on_action, on_search_key);
    let chips: Vec<AnyElement> = INBOX_FILTERS
        .iter()
        .map(|filter| {
            let filter = *filter;
            widgets::chip(
                theme,
                format!("inbox-filter-{}", filter.label()),
                filter.label(),
                view.filter == filter,
                click(&on_action, InboxAction::SetFilter(filter)),
            )
            .into_any_element()
        })
        .collect();
    let mut children = vec![header.into_any_element()];
    children.push(widgets::chip_group(theme, chips).into_any_element());
    children.push(list::render(theme, view, &on_action).into_any_element());
    crate::shell::page::panel().child(module::page("inbox-page", false, children))
}

pub(crate) fn click<F>(
    on_action: &F,
    action: InboxAction,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static
where
    F: Fn(InboxAction, &mut Window, &mut App) + Clone + 'static,
{
    let handler = on_action.clone();
    move |_, window, cx| {
        cx.stop_propagation();
        handler(action, window, cx);
    }
}
