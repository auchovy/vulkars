// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 定时任务的基础类型与中文描述。
//! 对应 Electron `packages/app/src/scheduled/describe.ts` 与 `@vulkara/schema/schedule`。

/// 任务触发方式。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ScheduleWhen {
    /// 一次性的相对时长，如 “2 hours”。
    In(String),
    /// 指定时刻。
    At(String),
    /// 固定间隔，如 “1 hour”。
    Every(String),
    /// Cron 表达式。
    Cron(String),
}

impl ScheduleWhen {
    /// 一行可读的触发描述，如 “每 1 hours” 或 “Cron 0 9 * * 1-5”。
    pub fn describe(&self) -> String {
        match self {
            Self::In(duration) => format!("{duration}后"),
            Self::At(at) => format!("在 {at}"),
            Self::Every(duration) => format!("每 {duration}"),
            Self::Cron(cron) => format!("Cron {cron}"),
        }
    }
}

/// 任务生命周期状态。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScheduleStatus {
    Active,
    Paused,
    Done,
}

impl ScheduleStatus {
    pub fn label(self) -> &'static str {
        match self {
            Self::Active => "运行中",
            Self::Paused => "已暂停",
            Self::Done => "已完成",
        }
    }
}

/// 最近一次运行结果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScheduleOutcome {
    Fired,
    Late,
    Checked,
    Expired,
    Skipped,
    Disabled,
    Failed,
}

impl ScheduleOutcome {
    pub fn label(self) -> &'static str {
        match self {
            Self::Fired => "已运行",
            Self::Late => "延迟运行",
            Self::Checked => "已检查",
            Self::Expired => "已过期",
            Self::Skipped => "已跳过",
            Self::Disabled => "已禁用",
            Self::Failed => "失败",
        }
    }
}

/// 紧凑的本地时间戳；缺省显示破折号，保持行高。
pub fn format_time(millis: Option<i64>) -> String {
    let Some(millis) = millis else {
        return "—".to_string();
    };
    if millis <= 0 {
        return "—".to_string();
    }
    let days = millis.div_euclid(86_400_000);
    let millis_of_day = millis.rem_euclid(86_400_000);
    let (_, month, day) = civil_from_days(days);
    let minutes = millis_of_day / 60_000;
    let hour = minutes / 60;
    let minute = minutes % 60;
    format!("{month}月{day}日 {hour:02}:{minute:02}")
}

/// 任务名：名称非空时用名称，否则退回触发描述。
pub fn task_name(name: Option<&str>, when: &ScheduleWhen) -> String {
    match name.map(str::trim).filter(|name| !name.is_empty()) {
        Some(name) => name.to_string(),
        None => when.describe(),
    }
}

fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}
