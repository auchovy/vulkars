// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 新建任务表单编辑的重复规则，以及它与 `when`、Cron 表达式之间的双向映射。
//! 对应 Electron `packages/app/src/scheduled/recurrence.ts`。

use std::collections::BTreeSet;

/// 新建表单编辑的重复规则。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Recurrence {
    Hourly {
        hours: u32,
    },
    Daily {
        time: String,
    },
    /// `days` 使用 ISO 星期编号：1 是周一，7 是周日。
    Weekly {
        days: Vec<u32>,
        time: String,
    },
    Monthly {
        day: u32,
        time: String,
    },
    Cron {
        cron: String,
    },
}

/// 频率选择项（与 `FREQUENCY_OPTIONS` 对齐）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrequencyKind {
    Hourly,
    Daily,
    Weekly,
    Monthly,
    Cron,
}

impl FrequencyKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Hourly => "每小时",
            Self::Daily => "每天",
            Self::Weekly => "每周",
            Self::Monthly => "每月",
            Self::Cron => "自定义",
        }
    }
}

/// 创建请求接受的 `when`。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WhenInput {
    Every { every: String, tz: String },
    Cron { cron: String, tz: String },
}

pub fn default_recurrence() -> Recurrence {
    Recurrence::Daily {
        time: "09:00".to_string(),
    }
}

impl Recurrence {
    pub fn kind(&self) -> FrequencyKind {
        match self {
            Self::Hourly { .. } => FrequencyKind::Hourly,
            Self::Daily { .. } => FrequencyKind::Daily,
            Self::Weekly { .. } => FrequencyKind::Weekly,
            Self::Monthly { .. } => FrequencyKind::Monthly,
            Self::Cron { .. } => FrequencyKind::Cron,
        }
    }

    /// 切换频率时重置为该频率的默认规则。
    pub fn for_kind(kind: FrequencyKind) -> Recurrence {
        match kind {
            FrequencyKind::Hourly => Self::Hourly { hours: 1 },
            FrequencyKind::Daily => Self::Daily {
                time: "09:00".into(),
            },
            FrequencyKind::Weekly => Self::Weekly {
                days: vec![1],
                time: "09:00".into(),
            },
            FrequencyKind::Monthly => Self::Monthly {
                day: 1,
                time: "09:00".into(),
            },
            FrequencyKind::Cron => Self::Cron {
                cron: "0 9 * * *".into(),
            },
        }
    }
}

/// 重复规则里的一天中的时刻（`HH:MM`）。
pub fn time_of(recurrence: &Recurrence) -> Option<&str> {
    match recurrence {
        Recurrence::Daily { time }
        | Recurrence::Weekly { time, .. }
        | Recurrence::Monthly { time, .. } => Some(time),
        _ => None,
    }
}

/// 读取 `HH:MM`，非法部分分别回退到 9 时与 0 分。
pub fn clock_of(time: &str) -> (u32, u32) {
    let mut parts = time.split(':');
    let hour = parts
        .next()
        .and_then(|value| value.parse::<i64>().ok())
        .filter(|hour| (0..=23).contains(hour))
        .map(|hour| hour as u32)
        .unwrap_or(9);
    let minute = parts
        .next()
        .and_then(|value| value.parse::<i64>().ok())
        .filter(|minute| (0..=59).contains(minute))
        .map(|minute| minute as u32)
        .unwrap_or(0);
    (hour, minute)
}

pub fn format_clock(hour: u32, minute: u32) -> String {
    format!("{hour:02}:{minute:02}")
}

pub fn cron_of(recurrence: &Recurrence) -> String {
    if let Recurrence::Cron { cron } = recurrence {
        return cron.clone();
    }
    let time = time_of(recurrence).unwrap_or("00:00");
    let (hour, minute) = clock_of(time);
    match recurrence {
        Recurrence::Hourly { hours } => format!("{minute} */{hours} * * *"),
        Recurrence::Daily { .. } => format!("{minute} {hour} * * *"),
        Recurrence::Weekly { days, .. } => {
            let mut sorted = days.clone();
            sorted.sort_unstable();
            let joined = sorted
                .into_iter()
                .map(|day| if day == 7 { 0 } else { day })
                .map(|day| day.to_string())
                .collect::<Vec<_>>()
                .join(",");
            let days = if joined.is_empty() {
                "*".to_string()
            } else {
                joined
            };
            format!("{minute} {hour} * * {days}")
        }
        Recurrence::Monthly { day, .. } => format!("{minute} {hour} {day} * *"),
        Recurrence::Cron { .. } => unreachable!("已在函数开头返回"),
    }
}

/// 创建调用接受的 `when`：按小时间隔为 `every`，其余为 Cron。
pub fn when_of(recurrence: &Recurrence, tz: &str) -> WhenInput {
    match recurrence {
        Recurrence::Hourly { hours } => WhenInput::Every {
            every: format!("{hours} {}", if *hours == 1 { "hour" } else { "hours" }),
            tz: tz.to_string(),
        },
        _ => WhenInput::Cron {
            cron: cron_of(recurrence),
            tz: tz.to_string(),
        },
    }
}

/// 保留用户选的频率，只采用提示词推断出的时刻、星期或日期。
pub fn merge_recurrence(choice: Recurrence, inferred: Option<&Recurrence>) -> Recurrence {
    let Some(inferred) = inferred else {
        return choice;
    };
    let time = time_of(inferred).map(str::to_string);
    match choice {
        Recurrence::Hourly { .. } | Recurrence::Cron { .. } => choice,
        Recurrence::Daily { time: chosen } => match time {
            Some(time) => Recurrence::Daily { time },
            None => Recurrence::Daily { time: chosen },
        },
        Recurrence::Weekly { days, time: chosen } => Recurrence::Weekly {
            days: match inferred {
                Recurrence::Weekly { days, .. } => days.clone(),
                _ => days,
            },
            time: time.unwrap_or(chosen),
        },
        Recurrence::Monthly { day, time: chosen } => Recurrence::Monthly {
            day: match inferred {
                Recurrence::Monthly { day, .. } => *day,
                _ => day,
            },
            time: time.unwrap_or(chosen),
        },
    }
}

/// 把 Cron 读回预设；六字段表达式取分及之后的字段。
pub fn recurrence_of_cron(cron: &str) -> Recurrence {
    let source: Vec<&str> = cron.split_whitespace().collect();
    let fields: Vec<&str> = if source.len() == 6 {
        source[1..].to_vec()
    } else {
        source
    };
    if fields.len() != 5 {
        return Recurrence::Cron {
            cron: cron.to_string(),
        };
    }
    let [minute_field, hour_field, dom_field, month_field, dow_field] =
        [fields[0], fields[1], fields[2], fields[3], fields[4]];
    let normalized = fields.join(" ");
    let as_cron = || Recurrence::Cron {
        cron: normalized.clone(),
    };

    if month_field != "*" {
        return as_cron();
    }
    let Some(minute) = plain_number(minute_field) else {
        return as_cron();
    };

    if dom_field == "*" && dow_field == "*" {
        let Some(hour) = plain_number(hour_field) else {
            return as_cron();
        };
        return Recurrence::Daily {
            time: format_clock(hour as u32, minute as u32),
        };
    }

    if dom_field == "*" {
        let Some(days) = weekdays_of(dow_field) else {
            return as_cron();
        };
        let Some(hour) = plain_number(hour_field) else {
            return as_cron();
        };
        return Recurrence::Weekly {
            days,
            time: format_clock(hour as u32, minute as u32),
        };
    }

    if dow_field == "*" {
        let Some(hour) = plain_number(hour_field) else {
            return as_cron();
        };
        let Some(day) = plain_number(dom_field) else {
            return as_cron();
        };
        return Recurrence::Monthly {
            day: day as u32,
            time: format_clock(hour as u32, minute as u32),
        };
    }

    as_cron()
}

pub fn is_valid_cron(cron: &str) -> bool {
    parse_cron(cron).is_some()
}

fn plain_number(field: &str) -> Option<u64> {
    if field.is_empty() || !field.chars().all(|ch| ch.is_ascii_digit()) {
        return None;
    }
    field.parse::<u64>().ok()
}

/// ISO 星期入、Cron 星期日出：1–7 且周日最后。
fn weekdays_of(field: &str) -> Option<Vec<u32>> {
    let values = parse_field(field, 0, 7)?;
    let unique: BTreeSet<u32> = values
        .into_iter()
        .map(|day| if day == 0 || day == 7 { 7 } else { day })
        .collect();
    Some(unique.into_iter().collect())
}

/// 解析后的五字段 Cron。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedCron {
    pub minutes: BTreeSet<u32>,
    pub hours: BTreeSet<u32>,
    pub days_of_month: BTreeSet<u32>,
    pub months: BTreeSet<u32>,
    pub days_of_week: BTreeSet<u32>,
    pub any_day_of_month: bool,
    pub any_day_of_week: bool,
}

pub fn parse_cron(cron: &str) -> Option<ParsedCron> {
    let fields: Vec<&str> = cron.split_whitespace().collect();
    if fields.len() != 5 {
        return None;
    }
    let [minute_field, hour_field, dom_field, month_field, dow_field] =
        [fields[0], fields[1], fields[2], fields[3], fields[4]];
    let minutes = parse_field(minute_field, 0, 59)?;
    let hours = parse_field(hour_field, 0, 23)?;
    let days_of_month = parse_field(dom_field, 1, 31)?;
    let months = parse_field(month_field, 1, 12)?;
    let mut days_of_week = parse_field(dow_field, 0, 7)?;

    // 周日既是 0 也是 7，规范化后只需检查一次成员。
    let had_seven = days_of_week.remove(&7);
    if had_seven {
        days_of_week.insert(0);
    }

    Some(ParsedCron {
        minutes,
        hours,
        days_of_month,
        months,
        days_of_week,
        any_day_of_month: dom_field == "*",
        any_day_of_week: dow_field == "*",
    })
}

fn parse_field(field: &str, min: u32, max: u32) -> Option<BTreeSet<u32>> {
    let mut values = BTreeSet::new();
    for part in field.split(',') {
        let (body, step_text) = match part.split_once('/') {
            Some((body, step)) => (body, Some(step)),
            None => (part, None),
        };
        let step = match step_text {
            None => 1,
            Some(text) => {
                if text.is_empty() || !text.chars().all(|ch| ch.is_ascii_digit()) {
                    return None;
                }
                let parsed = text.parse::<i64>().ok()?;
                if parsed < 1 {
                    return None;
                }
                parsed
            }
        };
        let (from, to) = if body == "*" {
            (min as i64, max as i64)
        } else if body.contains('-') {
            read_range(body)?
        } else {
            read_range(&format!("{body}-{body}"))?
        };
        if from < min as i64 || to > max as i64 || from > to {
            return None;
        }
        let mut value = from;
        while value <= to {
            values.insert(value as u32);
            value += step;
        }
    }
    if values.is_empty() {
        None
    } else {
        Some(values)
    }
}

fn read_range(body: &str) -> Option<(i64, i64)> {
    let mut parts = body.split('-');
    let from_text = parts.next().unwrap_or("");
    let to_text = parts.next().unwrap_or("");
    if from_text.is_empty()
        || to_text.is_empty()
        || !from_text.chars().all(|ch| ch.is_ascii_digit())
        || !to_text.chars().all(|ch| ch.is_ascii_digit())
    {
        return None;
    }
    Some((from_text.parse().ok()?, to_text.parse().ok()?))
}
