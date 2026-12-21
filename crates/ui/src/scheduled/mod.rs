// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 定时任务屏幕视觉组件：标题栏、任务列表与筛选、任务详情、执行日志与新建表单。
//!
//! 组件只接收借用视图数据与 [`ScheduledAction`]；任务状态机、表单状态、
//! 数据投影和动作接线由 app 层负责。

mod detail;
mod list;
mod logs;
mod new_task;
mod screen;

pub use detail::{DetailView, StatusAction};
pub use list::{FilterChipView, ListBody, ListView, TaskRowView};
pub use logs::{LogEntryView, LogsView};
pub use new_task::{FormStep, FrequencyView, NewTaskView, PermissionView, ProjectView};
pub use screen::{PaneView, ScheduledAction, ScheduledView, render};

/// 任务状态的视觉色调。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Neutral,
    Critical,
    Success,
}
