// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 定时任务融合页布局：单栏页头、状态分组卡片、内联展开详情与新建表单页。
//! 对应 Electron `packages/app/src/scheduled/{route,new-dialog}.tsx`。
//!
//! 只负责视图数据与布局组合，通用组件来自 `crate::module`；
//! 状态机、表单状态、数据投影与动作接线由 [`super::screen`] 负责。

mod detail;
mod list;
mod logs;
mod new_task;
mod page;

use gpui::{App, ClickEvent, Window};

pub use detail::{StatusAction, TaskBodyView};
pub use list::{TaskEmptyView, TaskGroupView, TaskRowView};
pub use logs::{LogEntryView, LogsView};
pub use new_task::{FormStep, FrequencyView, NewTaskView, PermissionView, ProjectView};
pub use page::{PaneView, ScheduledView, render};
pub use crate::module::Tone;

/// 定时任务交互动作；只携带索引，避免闭包捕获字符串。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScheduledAction {
    /// 展开或收起页头搜索框。
    ToggleSearch,
    /// 重新加载任务列表。
    Retry,
    /// 打开发新建任务表单页。
    OpenNewTask,
    /// 展开或折叠可见列表中的第若干条任务。
    SelectTask(usize),
    /// 暂停或恢复当前展开的任务。
    ToggleTaskStatus,
    /// 删除当前展开的任务。
    DeleteTask,
    /// 关闭新建任务表单页。
    CancelNewTask,
    NextStep,
    BackStep,
    SubmitNewTask,
    ChooseFrequency(usize),
    ChooseProject(usize),
    ChoosePermission(usize),
}

pub(crate) fn click<F>(
    on_action: &F,
    action: ScheduledAction,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static
where
    F: Fn(ScheduledAction, &mut Window, &mut App) + Clone + 'static,
{
    let handler = on_action.clone();
    move |_, window, cx| {
        cx.stop_propagation();
        handler(action, window, cx);
    }
}
