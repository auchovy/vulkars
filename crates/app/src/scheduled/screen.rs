// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 定时任务屏幕：业务状态、事件处理与视图投影；视觉组件位于 [`ui::scheduled`]。
//! 对应 Electron `packages/app/src/scheduled/{route,new-dialog}.tsx`。
//!
//! 列表是单栏融合页：任务按运行中/已暂停/已完成分组，点击卡片内联展开详情。

use std::collections::BTreeMap;

use gpui::{
    ClickEvent, Context, Entity, FocusHandle, IntoElement, KeyDownEvent, Render, Subscription,
    Window,
};

use ui::theme::Theme;

use crate::navigation::Navigation;

use super::describe::{ScheduleOutcome, ScheduleStatus, format_time};
use super::machine::{TaskEvent, TaskState, tasks_of, transition};
use super::model::{
    NewTaskEvent, NewTaskForm, NewTaskInput, NewTaskStep, PermissionScope, ProjectOption, RunLogs,
    ScheduleInfo, ScheduleTone, ScheduledFilter, default_folder_name, output_preview, prompt_of,
    tone_of, visible,
};
use super::recurrence::{FrequencyKind, Recurrence};
use super::view::{
    FormStep, FrequencyView, LogEntryView, LogsView, NewTaskView, PaneView, PermissionView,
    ProjectView, ScheduledAction, ScheduledView, StatusAction, TaskBodyView, TaskEmptyView,
    TaskGroupView, TaskRowView, Tone,
};

const FREQUENCIES: [FrequencyKind; 5] = [
    FrequencyKind::Hourly,
    FrequencyKind::Daily,
    FrequencyKind::Weekly,
    FrequencyKind::Monthly,
    FrequencyKind::Cron,
];

const PERMISSION_SCOPES: [PermissionScope; 2] =
    [PermissionScope::Default, PermissionScope::ReadOnly];

/// 当前协议与后端没有定时任务接口；未接入前隐藏所有写操作，避免点击后报错。
const SCHEDULE_BACKEND_SUPPORTED: bool = false;

/// 定时任务屏幕实体。主 agent 在路由分发处用 [`Screen::new`] 创建并按需渲染。
pub struct Screen {
    _navigation_sub: Subscription,
    pub state: TaskState,
    pub query: String,
    pub search_open: bool,
    pub search_focus: FocusHandle,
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
            query: String::new(),
            search_open: false,
            search_focus: cx.focus_handle(),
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

    /// 驱动层拿到创建结果后调用：成功时替换列表并关闭表单，失败时保留表单供修改重试。
    pub fn finish_create(&mut self, saved: Option<ScheduleInfo>, cx: &mut Context<Self>) {
        self.pending_create = None;
        if let Some(form) = self.new_task.as_mut() {
            form.apply(NewTaskEvent::SubmitDone);
        }
        if let Some(task) = saved {
            self.new_task = None;
            self.query.clear();
            self.selected = Some(task.id.clone());
            self.expanded = Some(task.id.clone());
            self.dispatch(TaskEvent::TaskUpserted(task), cx);
            return;
        }
        cx.notify();
    }

    pub fn open_new_task(&mut self, cx: &mut Context<Self>) {
        if !SCHEDULE_BACKEND_SUPPORTED {
            return;
        }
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
        if !SCHEDULE_BACKEND_SUPPORTED {
            return;
        }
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
        let rows = visible(tasks_of(&self.state), ScheduledFilter::All, &self.query);
        let still_visible = |id: &str| rows.iter().any(|task| task.id == id);
        if self
            .selected
            .as_deref()
            .is_some_and(|id| !still_visible(id))
        {
            self.selected = None;
        }
        if self
            .expanded
            .as_deref()
            .is_some_and(|id| !still_visible(id))
        {
            self.expanded = None;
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

    fn on_action(&mut self, action: ScheduledAction, window: &mut Window, cx: &mut Context<Self>) {
        match action {
            ScheduledAction::ToggleSearch => {
                self.search_open = !self.search_open;
                if self.search_open {
                    window.focus(&self.search_focus, cx);
                } else {
                    self.query.clear();
                    self.sync_selection();
                }
                cx.notify();
            }
            ScheduledAction::Retry => {
                if SCHEDULE_BACKEND_SUPPORTED {
                    self.dispatch(TaskEvent::LoadStarted, cx);
                }
            }
            ScheduledAction::OpenNewTask => self.open_new_task(cx),
            ScheduledAction::SelectTask(index) => {
                let rows = self.flat_visible();
                let Some(task) = rows.get(index) else {
                    return;
                };
                self.select(&task.id);
                cx.notify();
            }
            // 后端未接入暂停/恢复/删除接口，详情页不展示这些按钮。
            ScheduledAction::ToggleTaskStatus | ScheduledAction::DeleteTask => {}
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

    /// 搜索过滤后的任务按状态分组：运行中、已暂停、已完成，只保留非空分组。
    fn grouped_tasks(&self) -> Vec<(&'static str, Vec<ScheduleInfo>)> {
        let rows = visible(tasks_of(&self.state), ScheduledFilter::All, &self.query);
        let mut groups = Vec::new();
        for (title, status) in [
            ("运行中", ScheduleStatus::Active),
            ("已暂停", ScheduleStatus::Paused),
            ("已完成", ScheduleStatus::Done),
        ] {
            let tasks: Vec<ScheduleInfo> = rows
                .iter()
                .filter(|task| task.status == status)
                .cloned()
                .collect();
            if !tasks.is_empty() {
                groups.push((title, tasks));
            }
        }
        groups
    }

    /// 与卡片渲染顺序一致的可见任务扁平列表。
    fn flat_visible(&self) -> Vec<ScheduleInfo> {
        self.grouped_tasks()
            .into_iter()
            .flat_map(|(_, tasks)| tasks)
            .collect()
    }

    fn on_search_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        if event.keystroke.key.eq_ignore_ascii_case("escape") {
            if self.query.is_empty() {
                self.search_open = false;
            } else {
                self.query.clear();
                self.sync_selection();
            }
            cx.notify();
            return;
        }
        if ui::module::edit_query(&mut self.query, event) {
            self.sync_selection();
            cx.notify();
        }
    }
}

fn view_tone(tone: ScheduleTone) -> Tone {
    match tone {
        ScheduleTone::Critical => Tone::Danger,
        ScheduleTone::Success => Tone::Success,
    }
}

impl Render for Screen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::from_appearance(window.appearance());
        let tasks = tasks_of(&self.state);
        let rows = visible(tasks, ScheduledFilter::All, &self.query);

        let names: Vec<String> = rows.iter().map(ScheduleInfo::display_name).collect();
        let whens: Vec<String> = rows.iter().map(|task| task.when.describe()).collect();
        let next_runs: Vec<String> = rows
            .iter()
            .map(|task| format_time(task.next_due_at))
            .collect();
        let last_fireds: Vec<String> = rows
            .iter()
            .map(|task| format_time(task.last_fired_at))
            .collect();
        let projects: Vec<String> = rows
            .iter()
            .map(|task| self.project_of(task).unwrap_or_else(|| "—".to_string()))
            .collect();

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

        let row_views: Vec<TaskRowView<'_>> = rows
            .iter()
            .enumerate()
            .map(|(index, task)| {
                let tone = tone_of(task).map(view_tone).unwrap_or(Tone::Neutral);
                TaskRowView {
                    id: &task.id,
                    display_name: &names[index],
                    when: &whens[index],
                    status_label: task.status.label(),
                    tone,
                    failed: task.last_outcome == Some(ScheduleOutcome::Failed),
                    next_due: task.next_due_at.map(|_| next_runs[index].as_str()),
                    expanded: self.expanded.as_deref() == Some(task.id.as_str()),
                    body: TaskBodyView {
                        next_run: &next_runs[index],
                        project: &projects[index],
                        run_count: task.run_count,
                        last_outcome: task.last_outcome.map(ScheduleOutcome::label).unwrap_or("—"),
                        tone,
                        last_fired: &last_fireds[index],
                        fired: task.last_fired_at.is_some(),
                        output_preview: output_preview(task),
                        prompt: prompt_of(task),
                        logs,
                        last_output: task
                            .last_output
                            .as_deref()
                            .filter(|text| !text.trim().is_empty()),
                        status_action: if SCHEDULE_BACKEND_SUPPORTED {
                            match task.status {
                                ScheduleStatus::Done => None,
                                ScheduleStatus::Paused => Some(StatusAction::Resume),
                                ScheduleStatus::Active => Some(StatusAction::Pause),
                            }
                        } else {
                            None
                        },
                        busy: self.busy.as_deref() == Some(task.id.as_str()),
                        can_manage: SCHEDULE_BACKEND_SUPPORTED,
                    },
                }
            })
            .collect();

        let mut ordered: Vec<TaskRowView<'_>> = Vec::with_capacity(row_views.len());
        let mut group_specs: Vec<(&'static str, usize)> = Vec::new();
        for (title, status) in [
            ("运行中", ScheduleStatus::Active),
            ("已暂停", ScheduleStatus::Paused),
            ("已完成", ScheduleStatus::Done),
        ] {
            let start = ordered.len();
            for (task, view) in rows.iter().zip(&row_views) {
                if task.status == status {
                    ordered.push(*view);
                }
            }
            let count = ordered.len() - start;
            if count > 0 {
                group_specs.push((title, count));
            }
        }
        let mut group_views: Vec<TaskGroupView<'_>> = Vec::new();
        let mut offset = 0usize;
        for (title, count) in &group_specs {
            group_views.push(TaskGroupView {
                title,
                count: *count,
                tasks: &ordered[offset..offset + *count],
            });
            offset += *count;
        }

        let empty = if self.state.is_loading() && tasks.is_empty() {
            Some(TaskEmptyView::Loading)
        } else if tasks.is_empty() {
            Some(TaskEmptyView::Empty)
        } else if rows.is_empty() {
            Some(TaskEmptyView::NoMatches)
        } else {
            None
        };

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
            None => PaneView::List,
        };
        let view = ScheduledView {
            error: self.state.error_message(),
            query: &self.query,
            search_open: self.search_open,
            search_focus: &self.search_focus,
            can_create: SCHEDULE_BACKEND_SUPPORTED,
            empty,
            groups: &group_views,
            pane,
        };

        let this = cx.weak_entity();
        let on_action = move |action: ScheduledAction, window: &mut Window, cx: &mut gpui::App| {
            let _ = this.update(cx, |screen, cx| screen.on_action(action, window, cx));
        };
        let on_search_key = cx.listener(|this, event: &KeyDownEvent, _, cx| {
            this.on_search_key(event, cx);
        });
        let on_search_click = cx.listener(|this, _: &ClickEvent, window, cx| {
            window.focus(&this.search_focus, cx);
        });
        super::view::render(&theme, &view, on_action, on_search_key, on_search_click)
    }
}
