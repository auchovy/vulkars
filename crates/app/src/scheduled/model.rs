// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 定时任务模型：任务字段、筛选/搜索/排序、新建任务表单与运行日志状态。
//! 对应 Electron `packages/app/src/scheduled/{model.tsx,new-dialog.tsx}`。

use super::cron::local_time_zone;
use super::describe::{ScheduleOutcome, ScheduleStatus, ScheduleWhen, task_name};
use super::recurrence::{
    FrequencyKind, Recurrence, default_recurrence, is_valid_cron,
};

/// 一条定时任务（对应 `ScheduleInfo`）。
#[derive(Clone, Debug, PartialEq)]
pub struct ScheduleInfo {
    pub id: String,
    pub session_id: Option<String>,
    pub name: Option<String>,
    pub when: ScheduleWhen,
    pub tz: String,
    /// `action.type === "prompt"` 时的提示词；其他动作类型为空。
    pub prompt: String,
    pub status: ScheduleStatus,
    pub next_due_at: Option<i64>,
    pub run_count: u32,
    pub last_fired_at: Option<i64>,
    pub last_outcome: Option<ScheduleOutcome>,
    pub last_output: Option<String>,
    pub updated_at: i64,
}

impl ScheduleInfo {
    pub fn display_name(&self) -> String {
        task_name(self.name.as_deref(), &self.when)
    }
}

/// 定时任务筛选（与 `SCHEDULED_FILTERS` 一致）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScheduledFilter {
    All,
    Active,
    Paused,
    Failed,
}

pub const SCHEDULED_FILTERS: [ScheduledFilter; 4] = [
    ScheduledFilter::All,
    ScheduledFilter::Active,
    ScheduledFilter::Paused,
    ScheduledFilter::Failed,
];

impl ScheduledFilter {
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "全部",
            Self::Active => "运行中",
            Self::Paused => "已暂停",
            Self::Failed => "失败",
        }
    }
}

/// 失败的结果优先于生命周期状态，刚坏掉的任务绝不能显示成健康。
pub fn matches(task: &ScheduleInfo, filter: ScheduledFilter) -> bool {
    match filter {
        ScheduledFilter::All => true,
        ScheduledFilter::Failed => task.last_outcome == Some(ScheduleOutcome::Failed),
        ScheduledFilter::Active => task.status == ScheduleStatus::Active,
        ScheduledFilter::Paused => task.status == ScheduleStatus::Paused,
    }
}

pub fn prompt_of(task: &ScheduleInfo) -> &str {
    task.prompt.as_str()
}

/// 行与徽标使用的色调。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScheduleTone {
    Critical,
    Success,
}

pub fn tone_of(task: &ScheduleInfo) -> Option<ScheduleTone> {
    if task.last_outcome == Some(ScheduleOutcome::Failed) {
        return Some(ScheduleTone::Critical);
    }
    if task.status == ScheduleStatus::Active {
        return Some(ScheduleTone::Success);
    }
    None
}

/// 最近输出的第一行非空文本，让运行记录保持单行。
pub fn output_preview(task: &ScheduleInfo) -> Option<&str> {
    task.last_output
        .as_deref()?
        .split('\n')
        .map(str::trim)
        .find(|line| !line.is_empty())
}

/// 按筛选与搜索词收窄列表，运行中的任务在前，其次按下次运行时间升序。
pub fn visible(tasks: &[ScheduleInfo], filter: ScheduledFilter, query: &str) -> Vec<ScheduleInfo> {
    let needle = query.trim().to_lowercase();
    let mut rows: Vec<ScheduleInfo> = tasks
        .iter()
        .filter(|task| matches(task, filter))
        .filter(|task| {
            if needle.is_empty() {
                return true;
            }
            let haystack = format!(
                "{}\n{}",
                task.name.as_deref().unwrap_or(""),
                prompt_of(task)
            )
            .to_lowercase();
            haystack.contains(&needle)
        })
        .cloned()
        .collect();
    rows.sort_by(compare_visible);
    rows
}

fn compare_visible(left: &ScheduleInfo, right: &ScheduleInfo) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    if left.status != right.status {
        return match (left.status, right.status) {
            (ScheduleStatus::Active, _) => Ordering::Less,
            (_, ScheduleStatus::Active) => Ordering::Greater,
            _ => Ordering::Equal,
        };
    }
    let left_due = left.next_due_at.unwrap_or(i64::MAX);
    let right_due = right.next_due_at.unwrap_or(i64::MAX);
    left_due.cmp(&right_due)
}

/// 每个筛选下的任务数量，顺序与 `SCHEDULED_FILTERS` 一致。
pub fn counts(tasks: &[ScheduleInfo]) -> Vec<(ScheduledFilter, usize)> {
    SCHEDULED_FILTERS
        .into_iter()
        .map(|filter| {
            (
                filter,
                tasks.iter().filter(|task| matches(task, filter)).count(),
            )
        })
        .collect()
}

/// 一次运行产生的执行日志。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunLog {
    pub id: String,
    pub at: i64,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RunLogs {
    Idle,
    Loading,
    Ready(Vec<RunLog>),
    Failed,
}

/// 新建对话框里可选的权限范围。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PermissionScope {
    Default,
    ReadOnly,
}

impl PermissionScope {
    pub fn label(self) -> &'static str {
        match self {
            Self::Default => "默认",
            Self::ReadOnly => "只读",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Default => "继承智能体自身的权限。",
            Self::ReadOnly => "禁止修改文件和执行命令。",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PermissionEffect {
    Allow,
    Deny,
    Ask,
}

impl PermissionEffect {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Allow => "allow",
            Self::Deny => "deny",
            Self::Ask => "ask",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PermissionRule {
    pub action: String,
    pub resource: String,
    pub effect: PermissionEffect,
}

/// 对话框里的项目选项。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectOption {
    pub directory: String,
    pub name: String,
}

/// 对话框两步：先问任务做什么，再问在哪里运行。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NewTaskStep {
    Task,
    Place,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NewTaskEvent {
    Next,
    Back,
    ChooseKind(FrequencyKind),
    SetCron(String),
    SetPrompt(String),
    SetName(String),
    SetDirectory(String),
    SetPermission(PermissionScope),
    SubmitStart,
    SubmitDone,
}

/// 新建定时任务表单（对应 `NewScheduledTaskDialog` 的 store）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewTaskForm {
    pub step: NewTaskStep,
    pub name: String,
    pub name_touched: bool,
    pub prompt: String,
    pub directory: String,
    pub permission: PermissionScope,
    pub recurrence: Recurrence,
    pub tz: String,
    pub submitting: bool,
}

/// 短于该长度的提示词还不足以描述执行时间。
pub const MIN_PROMPT: usize = 4;

pub fn default_folder_name(path: &str) -> String {
    let trimmed = path.trim_end_matches(['/', '\\']);
    trimmed
        .split(['/', '\\'])
        .filter(|part| !part.is_empty())
        .next_back()
        .map(str::to_string)
        .unwrap_or_else(|| path.to_string())
}

impl NewTaskForm {
    pub fn new(directory: &str) -> Self {
        Self {
            step: NewTaskStep::Task,
            name: String::new(),
            name_touched: false,
            prompt: String::new(),
            directory: directory.to_string(),
            permission: PermissionScope::Default,
            recurrence: default_recurrence(),
            tz: local_time_zone(),
            submitting: false,
        }
    }

    /// 切换步骤并回到顶部（渲染层在步骤变化时自行滚动容器）。
    pub fn go_to(&mut self, step: NewTaskStep) {
        self.step = step;
    }

    /// 名称跟随提示词首行，直到用户手动编辑；任务不会一直无名。
    pub fn set_prompt(&mut self, prompt: impl Into<String>) {
        self.prompt = prompt.into();
        if !self.name_touched {
            self.name = title_of(&self.prompt).unwrap_or_default();
        }
    }

    pub fn set_name(&mut self, name: impl Into<String>) {
        self.name_touched = true;
        self.name = name.into();
    }

    pub fn choose_kind(&mut self, kind: FrequencyKind) {
        self.recurrence = Recurrence::for_kind(kind);
    }

    pub fn set_cron(&mut self, cron: impl Into<String>) {
        self.recurrence = Recurrence::Cron { cron: cron.into() };
    }

    pub fn valid_cron(&self) -> bool {
        match &self.recurrence {
            Recurrence::Cron { cron } => is_valid_cron(cron),
            _ => true,
        }
    }

    pub fn valid_task(&self) -> bool {
        self.prompt.trim().chars().count() >= MIN_PROMPT && self.valid_cron()
    }

    pub fn valid(&self) -> bool {
        self.valid_task() && !self.directory.trim().is_empty()
    }

    /// 提交时把表单收窄为创建请求所需的值；无效返回 None。
    pub fn input(&self) -> Option<NewTaskInput> {
        if !self.valid() {
            return None;
        }
        let typed = self.name.trim();
        let name = if typed.is_empty() {
            title_of(&self.prompt).unwrap_or_default()
        } else {
            typed.to_string()
        };
        let permissions = match self.permission {
            PermissionScope::Default => Vec::new(),
            PermissionScope::ReadOnly => vec![
                PermissionRule {
                    action: "edit".into(),
                    resource: "*".into(),
                    effect: PermissionEffect::Deny,
                },
                PermissionRule {
                    action: "shell".into(),
                    resource: "*".into(),
                    effect: PermissionEffect::Deny,
                },
            ],
        };
        Some(NewTaskInput {
            name,
            prompt: self.prompt.trim().to_string(),
            directory: self.directory.trim().to_string(),
            permissions,
            recurrence: self.recurrence.clone(),
            tz: self.tz.clone(),
        })
    }

    /// 驱动层派发表单事件；与 [`NewTaskForm`] 的方法等价，便于统一接线。
    pub fn apply(&mut self, event: NewTaskEvent) {
        match event {
            NewTaskEvent::Next => {
                if self.valid_task() {
                    self.go_to(NewTaskStep::Place);
                }
            }
            NewTaskEvent::Back => self.go_to(NewTaskStep::Task),
            NewTaskEvent::ChooseKind(kind) => self.choose_kind(kind),
            NewTaskEvent::SetCron(cron) => self.set_cron(cron),
            NewTaskEvent::SetPrompt(prompt) => self.set_prompt(prompt),
            NewTaskEvent::SetName(name) => self.set_name(name),
            NewTaskEvent::SetDirectory(directory) => self.directory = directory,
            NewTaskEvent::SetPermission(permission) => self.permission = permission,
            NewTaskEvent::SubmitStart => {
                if self.valid() && !self.submitting {
                    self.submitting = true;
                }
            }
            NewTaskEvent::SubmitDone => self.submitting = false,
        }
    }
}

/// 模型根据提示词推断时区；不是合法 IANA 名称时回退到表单已显示的时区。
pub fn read_time_zone(value: Option<&str>) -> Option<String> {
    let value = value?.trim();
    if value.is_empty() || value.starts_with('/') || value.contains("..") {
        return None;
    }
    if !value
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '/' | '_' | '+' | '-'))
    {
        return None;
    }
    Some(value.to_string())
}

/// 提交给创建流程的值（对应 `NewTaskInput`）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewTaskInput {
    pub name: String,
    pub prompt: String,
    pub directory: String,
    pub permissions: Vec<PermissionRule>,
    pub recurrence: Recurrence,
    pub tz: String,
}

/// 提示词首行前 60 个字符，作为默认名称。
pub fn title_of(prompt: &str) -> Option<String> {
    let line = prompt
        .split('\n')
        .map(str::trim)
        .find(|line| !line.is_empty())?;
    Some(line.chars().take(60).collect())
}
