// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 定时任务列表的加载状态机。
//! 对应 Electron `packages/app/src/scheduled/machine.ts`。

use super::model::ScheduleInfo;

/// 页面已知的任务列表；列表独占这份状态，不用旁边的布尔量重复阶段。
#[derive(Clone, Debug, PartialEq)]
pub enum TaskState {
    Loading,
    Refreshing(Vec<ScheduleInfo>),
    Ready(Vec<ScheduleInfo>),
    /// 加载失败保留已显示的内容，重试时不会变成空白页。
    Error {
        message: String,
        tasks: Vec<ScheduleInfo>,
    },
}

impl TaskState {
    pub fn is_loading(&self) -> bool {
        matches!(self, Self::Loading)
    }

    pub fn error_message(&self) -> Option<&str> {
        match self {
            Self::Error { message, .. } => Some(message),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum TaskEvent {
    LoadStarted,
    LoadSucceeded(Vec<ScheduleInfo>),
    LoadFailed(String),
    TaskUpserted(ScheduleInfo),
    TaskRemoved(String),
}

/// 页面应当渲染的行：无论新鲜、刷新中还是错误后保留的旧列表。
pub fn tasks_of(state: &TaskState) -> &[ScheduleInfo] {
    match state {
        TaskState::Loading => &[],
        TaskState::Refreshing(tasks) | TaskState::Ready(tasks) | TaskState::Error { tasks, .. } => {
            tasks
        }
    }
}

/// 任务变更只在已有列表后才有意义；加载途中到达的事件保持原状态，由驱动重新加载。
pub fn transition(state: TaskState, event: TaskEvent) -> TaskState {
    match event {
        TaskEvent::LoadStarted => match state {
            // 只有首次加载会清空页面；重新加载保留行并显示头部进度。
            TaskState::Loading => TaskState::Loading,
            other => TaskState::Refreshing(tasks_of(&other).to_vec()),
        },
        TaskEvent::LoadSucceeded(tasks) => TaskState::Ready(tasks),
        TaskEvent::LoadFailed(message) => TaskState::Error {
            message,
            tasks: tasks_of(&state).to_vec(),
        },
        TaskEvent::TaskUpserted(task) => match state {
            TaskState::Loading => TaskState::Loading,
            TaskState::Refreshing(mut tasks) => {
                upsert(&mut tasks, task);
                TaskState::Refreshing(tasks)
            }
            TaskState::Ready(mut tasks) => {
                upsert(&mut tasks, task);
                TaskState::Ready(tasks)
            }
            TaskState::Error {
                tasks: mut list, ..
            } => {
                upsert(&mut list, task);
                TaskState::Ready(list)
            }
        },
        TaskEvent::TaskRemoved(id) => match state {
            TaskState::Loading => TaskState::Loading,
            TaskState::Refreshing(mut tasks) => {
                tasks.retain(|task| task.id != id);
                TaskState::Refreshing(tasks)
            }
            TaskState::Ready(mut tasks) => {
                tasks.retain(|task| task.id != id);
                TaskState::Ready(tasks)
            }
            TaskState::Error {
                tasks: mut list, ..
            } => {
                list.retain(|task| task.id != id);
                TaskState::Ready(list)
            }
        },
    }
}

fn upsert(tasks: &mut Vec<ScheduleInfo>, task: ScheduleInfo) {
    match tasks.iter_mut().find(|candidate| candidate.id == task.id) {
        Some(existing) => *existing = task,
        None => tasks.push(task),
    }
}
