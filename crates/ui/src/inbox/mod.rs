// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 收件箱屏幕视觉组件：顶部标题栏、左侧筛选分组列表与右侧详情面板。
//!
//! 组件只接收借用式视图数据与 [`InboxAction`]，不感知收件箱模型；
//! 状态、筛选、查询与动作映射由 app 层负责。

mod detail;
mod header;
mod item;
mod list;
mod time;

use gpui::{App, ClickEvent, Div, Window, div, prelude::*, px};

use crate::theme::Theme;

pub use detail::{
    InboxDetailItemView, InboxDetailView, InboxFactView, InboxResolutionView,
};
pub use item::{InboxItemKind, InboxItemStatus, InboxItemView};
pub use list::{
    InboxEmptyView, InboxFilterView, InboxGroupHeaderView, InboxGroupView, InboxListView,
};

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
    /// 切换到 `filters` 中对应下标的筛选项。
    SelectFilter(usize),
    /// 展开或折叠已完成分组。
    ToggleDone,
    /// 选中可见列表中的第若干条事项。
    SelectItem(usize),
    MarkAllSeen,
    /// 空态下打开定时任务页面。
    OpenScheduled,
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
    pub filters: &'a [InboxFilterView<'a>],
    pub list: InboxListView<'a>,
    pub detail: InboxDetailView<'a>,
}

/// 渲染可交互收件箱屏幕；`on_action` 在点击时收到动作，事件边界只持有
/// 它捕获的轻量实体或小 id。
pub fn render<F>(theme: &Theme, view: &InboxView<'_>, on_action: F) -> Div
where
    F: Fn(InboxAction, &mut Window, &mut App) + Clone + 'static,
{
    div()
        .size_full()
        .flex()
        .flex_col()
        .bg(theme.colors.main_bg)
        .text_color(theme.colors.text_base)
        .child(header::render(theme, view, &on_action))
        .child(
            div()
                .flex_1()
                .min_h(px(0.))
                .flex()
                .flex_row()
                .child(list::render(theme, view, &on_action))
                .child(detail::render(
                    theme,
                    &view.detail,
                    view.now,
                    &on_action,
                )),
        )
}

pub(crate) fn click<F>(
    on_action: &F,
    action: InboxAction,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static
where
    F: Fn(InboxAction, &mut Window, &mut App) + Clone + 'static,
{
    let handler = on_action.clone();
    move |_, window, cx| handler(action, window, cx)
}
