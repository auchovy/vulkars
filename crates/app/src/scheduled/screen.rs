// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 定时任务屏幕：业务状态、事件处理与视图投影；视觉组件位于 [`ui::scheduled`]。
//! 对应 Electron `packages/app/src/scheduled/{route,new-dialog}.tsx`。

use std::collections::BTreeMap;

use gpui::{Context, Entity, IntoElement, Render, Subscription, Window};

use ui::scheduled::{
    DetailView, FilterChipView, FormStep, FrequencyView, ListBody, ListView, LogEntryView,
    LogsView, NewTaskView, PaneView, PermissionView, ProjectView, ScheduledAction, ScheduledView,
    StatusAction, TaskRowView, Tone,
};
use ui::theme::Theme;

use crate::navigation::Navigation;

use super::describe::{ScheduleOutcome, ScheduleStatus, format_time};
use super::machine::{TaskEvent, TaskState, tasks_of, transition};
use super::model::{
    NewTaskEvent, NewTaskForm, NewTaskInput, NewTaskStep, PermissionScope, ProjectOption,
    RunLogs, SCHEDULED_FILTERS, ScheduleInfo, ScheduleTone, ScheduledFilter,
    default_folder_name, matches, output_preview, prompt_of, tone_of, visible,
};
use super::recurrence::{FrequencyKind, Recurrence};

const FREQUENCIES: [FrequencyKind; 5] = [
    FrequencyKind::Hourly,
    FrequencyKind::Daily,
    FrequencyKind::Weekly,
    FrequencyKind::Monthly,
    FrequencyKind::Cron,
];

const PERMISSION_SCOPES: [PermissionScope; 2] =
    [PermissionScope::Default, PermissionScope::ReadOnly];

/// 定时任务屏幕实体。主 agent 在路由分发处用 [`Screen::new`] 创建并按需渲染。
pub struct Screen {
    _navigation_sub: Subscription,
    pub state: TaskState,
    pub filter: ScheduledFilter,
    pub query: String,
    pub selected: Option<String>,
    pub expanded: Option<String>,
    pub logs: RunLogs,
    pub projects: Vec<ProjectOption>,
    /// sessionID → 会话所在目录，用于把任务关联到项目名。
    pub session_directories: BTreeMap<String, String>,
    pub new_task: Option<NewTaskForm>,
    /// 等待驱动层处理的创建请求；处理完成后调用 [`Screen::finish_create`]。
    pub pending_create: Option<NewTaskInput>,
    pub busy: Option<String>,
}

impl Screen {
    pub fn new(cx: &mut Context<Self>, navigation: Entity<Navigation>) -> Self {
        let subscription = cx.observe(&navigation, |_, _, cx| cx.notify());
        Self {
            _navigation_sub: subscription,
            state: TaskState::Loading,
            filter: ScheduledFilter::All,
            query: String::new(),
            selected: None,
            expanded: None,
            logs: RunLogs::Idle,
            projects: Vec::new(),
            session_directories: BTreeMap::new(),
            new_task: None,
            pending_create: None,
            busy: None,
        }
    }

    /// 把列表事件交给状态机，并在可见集合变化后修正选中项。
    pub fn dispatch(&mut self, event: TaskEvent, cx: &mut Context<Self>) {
        let current = std::mem::replace(&mut self.state, TaskState::Loading);
        self.state = transition(current, event);
        self.sync_selection();
        cx.notify();
    }

    pub fn set_tasks(&mut self, tasks: Vec<ScheduleInfo>, cx: &mut Context<Self>) {
        self.dispatch(TaskEvent::LoadSucceeded(tasks), cx);
    }

    pub fn set_projects(&mut self, projects: Vec<ProjectOption>) {
        self.projects = projects;
    }

    pub fn set_session_directories(&mut self, directories: BTreeMap<String, String>) {
        self.session_directories = directories;
    }

    pub fn set_logs(&mut self, logs: RunLogs, cx: &mut Context<Self>) {
        self.logs = logs;
        cx.notify();
    }

    pub fn set_busy(&mut self, busy: Option<String>, cx: &mut Context<Self>) {
        self.busy = busy;
        cx.notify();
    }

    /// 驱动层拿到创建结果后调用：成功时替换列表并关闭对话框，失败时保留表单供修改重试。
    pub fn finish_create(&mut self, saved: Option<ScheduleInfo>, cx: &mut Context<Self>) {
        self.pending_create = None;
        if let Some(form) = self.new_task.as_mut() {
            form.apply(NewTaskEvent::SubmitDone);
        }
        if let Some(task) = saved {
            self.new_task = None;
            self.filter = ScheduledFilter::All;
            self.query.clear();
            self.selected = Some(task.id.clone());
            self.expanded = Some(task.id.clone());
            self.dispatch(TaskEvent::TaskUpserted(task), cx);
            return;
        }
        cx.notify();
    }

    pub fn open_new_task(&mut self, cx: &mut Context<Self>) {
        let directory = self
            .projects
            .first()
            .map(|project| project.directory.clone())
            .unwrap_or_default();
        self.new_task = Some(NewTaskForm::new(&directory));
        cx.notify();
    }

    pub fn close_new_task(&mut self, cx: &mut Context<Self>) {
        self.new_task = None;
        self.pending_create = None;
        cx.notify();
    }

    pub fn form_mut(&mut self) -> Option<&mut NewTaskForm> {
        self.new_task.as_mut()
    }

    fn submit_new_task(&mut self, cx: &mut Context<Self>) {
        let Some(form) = self.new_task.as_mut() else {
            return;
        };
        if !form.valid() || form.submitting {
            return;
        }
        form.apply(NewTaskEvent::SubmitStart);
        self.pending_create = form.input();
        cx.notify();
    }

    fn sync_selection(&mut self) {
        let rows = visible(tasks_of(&self.state), self.filter, &self.query);
        let still_visible = self
            .selected
            .as_deref()
            .is_some_and(|id| rows.iter().any(|task| task.id == id));
        if !still_visible {
            self.selected = rows.first().map(|task| task.id.clone());
        }
        let expanded_visible = self
            .expanded
            .as_deref()
            .is_some_and(|id| rows.iter().any(|task| task.id == id));
        if !expanded_visible {
            self.expanded = self.selected.clone();
        }
    }

    fn select(&mut self, id: &str) {
        let id = id.to_string();
        if self.expanded.as_deref() == Some(id.as_str()) {
            self.expanded = None;
        } else {
            self.expanded = Some(id.clone());
        }
        self.selected = Some(id);
    }

    fn set_status(&mut self, task: &ScheduleInfo, cx: &mut Context<Self>) {
        // 占位：真实接线时在此调用 schedule.pause / schedule.resume，再派发 task.upserted。
        let mut updated = task.clone();
        updated.status = if task.status == ScheduleStatus::Paused {
            ScheduleStatus::Active
        } else {
            ScheduleStatus::Paused
        };
        self.dispatch(TaskEvent::TaskUpserted(updated), cx);
    }

    fn remove(&mut self, task: &ScheduleInfo, cx: &mut Context<Self>) {
        // 占位：真实接线时在此调用 schedule.delete 与 session.remove。
        if self.selected.as_deref() == Some(task.id.as_str()) {
            self.selected = None;
        }
        if self.expanded.as_deref() == Some(task.id.as_str()) {
            self.expanded = None;
        }
        self.dispatch(TaskEvent::TaskRemoved(task.id.clone()), cx);
    }

    fn project_of(&self, task: &ScheduleInfo) -> Option<String> {
        let directory = task
            .session_id
            .as_ref()
            .and_then(|id| self.session_directories.get(id))?;
        if let Some(option) = self
            .projects
            .iter()
            .find(|project| project.directory == *directory)
        {
            return Some(option.name.clone());
        }
        Some(default_folder_name(directory))
    }

    fn on_action(&mut self, action: ScheduledAction, cx: &mut Context<Self>) {
        match action {
            ScheduledAction::Retry => self.dispatch(TaskEvent::LoadStarted, cx),
            ScheduledAction::OpenNewTask => self.open_new_task(cx),
            ScheduledAction::SelectFilter(index) => {
                let Some(filter) = SCHEDULED_FILTERS.get(index) else {
                    return;
                };
                self.filter = *filter;
                self.sync_selection();
                cx.notify();
            }
            ScheduledAction::SelectTask(index) => {
                let rows = visible(tasks_of(&self.state), self.filter, &self.query);
                let Some(task) = rows.get(index) else {
                    return;
                };
                self.select(&task.id);
                cx.notify();
            }
            ScheduledAction::ToggleTaskStatus => {
                let Some(task) = self.selected_task() else {
                    return;
                };
                self.set_status(&task, cx);
            }
            ScheduledAction::DeleteTask => {
                let Some(task) = self.selected_task() else {
                    return;
                };
                self.remove(&task, cx);
            }
            ScheduledAction::CancelNewTask => self.close_new_task(cx),
            ScheduledAction::NextStep => {
                if let Some(form) = self.new_task.as_mut() {
                    form.apply(NewTaskEvent::Next);
                }
                cx.notify();
            }
            ScheduledAction::BackStep => {
                if let Some(form) = self.new_task.as_mut() {
                    form.apply(NewTaskEvent::Back);
                }
                cx.notify();
            }
            ScheduledAction::SubmitNewTask => self.submit_new_task(cx),
            ScheduledAction::ChooseFrequency(index) => {
                if let Some(kind) = FREQUENCIES.get(index) {
                    if let Some(form) = self.new_task.as_mut() {
                        form.apply(NewTaskEvent::ChooseKind(*kind));
                    }
                }
                cx.notify();
            }
            ScheduledAction::ChooseProject(index) => {
                if let Some(project) = self.projects.get(index) {
                    let directory = project.directory.clone();
                    if let Some(form) = self.new_task.as_mut() {
                        form.apply(NewTaskEvent::SetDirectory(directory));
                    }
                }
                cx.notify();
            }
            ScheduledAction::ChoosePermission(index) => {
                if let Some(scope) = PERMISSION_SCOPES.get(index) {
                    if let Some(form) = self.new_task.as_mut() {
                        form.apply(NewTaskEvent::SetPermission(*scope));
                    }
                }
                cx.notify();
            }
        }
    }

    fn selected_task(&self) -> Option<ScheduleInfo> {
        let rows = visible(tasks_of(&self.state), self.filter, &self.query);
        let id = self.selected.as_deref()?;
        rows.iter().find(|task| task.id == id).cloned()
    }
}

fn view_tone(tone: ScheduleTone) -> Tone {
    match tone {
        ScheduleTone::Critical => Tone::Critical,
        ScheduleTone::Success => Tone::Success,
    }
}

impl Render for Screen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::from_appearance(window.appearance());
        let tasks = tasks_of(&self.state);
        let rows = visible(tasks, self.filter, &self.query);

        let names: Vec<String> = rows.iter().map(ScheduleInfo::display_name).collect();
        let whens: Vec<String> = rows.iter().map(|task| task.when.describe()).collect();
        let next_runs: Vec<String> = rows
            .iter()
            .map(|task| format_time(task.next_due_at))
            .collect();

        let filters: Vec<FilterChipView<'_>> = SCHEDULED_FILTERS
            .into_iter()
            .map(|filter| FilterChipView {
                label: filter.label(),
                count: tasks
                    .iter()
                    .filter(|task| matches(task, filter))
                    .count(),
                selected: filter == self.filter,
            })
            .collect();

        let row_views: Vec<TaskRowView<'_>> = rows
            .iter()
            .enumerate()
            .map(|(index, task)| TaskRowView {
                id: &task.id,
                display_name: &names[index],
                when: &whens[index],
                status_label: task.status.label(),
                tone: tone_of(task)
                    .map(view_tone)
                    .unwrap_or(Tone::Neutral),
                failed: task.last_outcome == Some(ScheduleOutcome::Failed),
                next_due: task.next_due_at.map(|_| next_runs[index].as_str()),
                selected: self.selected.as_deref() == Some(task.id.as_str()),
                expanded: self.expanded.as_deref() == Some(task.id.as_str()),
            })
            .collect();

        let body = if self.state.is_loading() && tasks.is_empty() {
            ListBody::Loading
        } else if tasks.is_empty() {
            ListBody::Empty
        } else if rows.is_empty() {
            ListBody::NoMatches
        } else {
            ListBody::Rows(&row_views)
        };

        let list = ListView {
            query: &self.query,
            filters: &filters,
            body,
        };

        let log_times: Vec<String> = match &self.logs {
            RunLogs::Ready(entries) => entries
                .iter()
                .map(|entry| format_time(Some(entry.at)))
                .collect(),
            _ => Vec::new(),
        };
        let log_views: Vec<LogEntryView<'_>> = match &self.logs {
            RunLogs::Ready(entries) => entries
                .iter()
                .zip(&log_times)
                .map(|(entry, at)| LogEntryView {
                    at,
                    text: &entry.text,
                })
                .collect(),
            _ => Vec::new(),
        };
        let logs = match &self.logs {
            RunLogs::Idle => LogsView::Idle,
            RunLogs::Loading => LogsView::Loading,
            RunLogs::Failed => LogsView::Failed,
            RunLogs::Ready(_) => LogsView::Ready(&log_views),
        };

        let selected_index = self
            .selected
            .as_deref()
            .and_then(|id| rows.iter().position(|task| task.id == id));
        let detail_project = selected_index.and_then(|index| self.project_of(&rows[index]));
        let detail_last_fired =
            selected_index.map(|index| format_time(rows[index].last_fired_at));
        let detail_view = selected_index.map(|index| {
            let task = &rows[index];
            DetailView {
                display_name: &names[index],
                when: &whens[index],
                status_label: task.status.label(),
                tz: &task.tz,
                next_run: &next_runs[index],
                project: detail_project.as_deref().unwrap_or("—"),
                run_count: task.run_count,
                last_outcome: task
                    .last_outcome
                    .map(ScheduleOutcome::label)
                    .unwrap_or("—"),
                tone: tone_of(task)
                    .map(view_tone)
                    .unwrap_or(Tone::Neutral),
                last_fired: detail_last_fired.as_deref().unwrap_or("—"),
                fired: task.last_fired_at.is_some(),
                output_preview: output_preview(task),
                prompt: prompt_of(task),
                logs,
                last_output: task
                    .last_output
                    .as_deref()
                    .filter(|text| !text.trim().is_empty()),
                status_action: match task.status {
                    ScheduleStatus::Done => None,
                    ScheduleStatus::Paused => Some(StatusAction::Resume),
                    ScheduleStatus::Active => Some(StatusAction::Pause),
                },
            }
        });

        let form = self.new_task.as_ref();
        let frequency_views: Vec<FrequencyView<'_>> = FREQUENCIES
            .iter()
            .map(|kind| FrequencyView {
                label: kind.label(),
                selected: form.is_some_and(|form| form.recurrence.kind() == *kind),
            })
            .collect();
        let project_views: Vec<ProjectView<'_>> = self
            .projects
            .iter()
            .map(|project| ProjectView {
                name: &project.name,
                directory: &project.directory,
                active: form.is_some_and(|form| form.directory == project.directory),
            })
            .collect();
        let permission_views: Vec<PermissionView<'_>> = PERMISSION_SCOPES
            .iter()
            .map(|scope| PermissionView {
                label: scope.label(),
                description: scope.description(),
                active: form.is_some_and(|form| form.permission == *scope),
            })
            .collect();
        let new_task_view = form.map(|form| NewTaskView {
            step: match form.step {
                NewTaskStep::Task => FormStep::Task,
                NewTaskStep::Place => FormStep::Place,
            },
            name: &form.name,
            prompt: &form.prompt,
            frequencies: &frequency_views,
            cron: match &form.recurrence {
                Recurrence::Cron { cron } => Some(cron.as_str()),
                _ => None,
            },
            cron_valid: form.valid_cron(),
            directory: &form.directory,
            projects: &project_views,
            permissions: &permission_views,
            submitting: form.submitting,
            can_next: form.valid_task(),
            can_submit: form.valid() && !form.submitting,
        });

        let pane = match new_task_view.as_ref() {
            Some(form) => PaneView::NewTask(form),
            None => PaneView::Detail(detail_view.as_ref()),
        };
        let view = ScheduledView {
            error: self.state.error_message(),
            show_new_button: self.new_task.is_none(),
            list,
            pane,
        };

        let this = cx.weak_entity();
        ui::scheduled::render(&theme, &view, move |action, _window, cx| {
            let _ = this.update(cx, |screen, cx| screen.on_action(action, cx));
        })
    }
}
