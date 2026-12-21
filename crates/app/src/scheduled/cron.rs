// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 定时任务提示词 → Cron 表达式：生成提示词并解析模型返回的 JSON。
//! 对应 Electron `packages/app/src/scheduled/cron.ts`。

/// 一次由提示词解析出的计划草稿。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScheduleDraft {
    /// 五或六字段 Cron 表达式。
    pub cron: String,
    /// 用请求语言写的简短频率，如 “every weekday”。
    pub frequency: String,
    /// 用请求语言写的时刻，如 “08:30”。
    pub time: String,
    /// IANA 时区。
    pub timezone: String,
}

/// 本机 IANA 时区。Rust 标准库没有时区查询，读取 `TZ` 环境变量；桌面接线时替换为系统时区。
pub fn local_time_zone() -> String {
    std::env::var("TZ")
        .ok()
        .map(|zone| zone.trim().to_string())
        .filter(|zone| !zone.is_empty())
        .unwrap_or_else(|| "UTC".to_string())
}

/// 把用户请求包装成一次性的计划生成提示词。
pub fn schedule_prompt(request: &str) -> String {
    let now = now_millis();
    [
        "Turn the request below into one recurring schedule.".to_string(),
        "Reply with JSON only, in this shape: {\"cron\":\"minute hour day-of-month month day-of-week\",\"frequency\":\"short cadence\",\"time\":\"clock time\",\"timezone\":\"IANA zone\"}".to_string(),
        format!(
            "Interpret the cron expression in the IANA time zone {}. The current local date and time is {}.",
            local_time_zone(),
            format_english_time(now)
        ),
        "The cron expression must have five fields and no seconds.".to_string(),
        "frequency is a short label such as \"every weekday\" and time is a clock time such as \"08:30\". Write both in the language of the request.".to_string(),
        "If the request has no recurring time, reply exactly {\"error\":\"no schedule\"}.".to_string(),
        String::new(),
        format!("Request: {request}"),
    ]
    .join("\n")
}

/// 解析生成回答里的首个 JSON 对象；失败或缺少合法 Cron 时返回 None。
pub fn parse_schedule(answer: &str) -> Option<ScheduleDraft> {
    let start = answer.find('{')?;
    let end = answer.rfind('}')?;
    if end <= start {
        return None;
    }
    let decoded: serde_json::Value = serde_json::from_str(&answer[start..=end]).ok()?;
    let record = decoded.as_object()?;
    let cron = record.get("cron").and_then(|value| value.as_str())?;
    let cron = read_cron(cron)?;
    let timezone = read_text(record.get("timezone"));
    Some(ScheduleDraft {
        cron,
        frequency: read_text(record.get("frequency")),
        time: read_text(record.get("time")),
        timezone: if timezone.is_empty() {
            local_time_zone()
        } else {
            timezone
        },
    })
}

fn read_text(value: Option<&serde_json::Value>) -> String {
    value
        .and_then(|value| value.as_str())
        .map(|text| text.trim().to_string())
        .unwrap_or_default()
}

fn token(field: &str) -> bool {
    !field.is_empty()
        && field.chars().all(|ch| {
            ch.is_ascii_alphanumeric()
                || matches!(ch, '*' | '/' | ',' | '?' | '#' | 'L' | 'W' | '-')
        })
}

/// 只接受五或六字段、首字段以 `*` 或数字开头、全部字段为合法 Cron 字符的表达式。
fn read_cron(value: &str) -> Option<String> {
    let fields: Vec<&str> = value.split_whitespace().collect();
    if fields.len() != 5 && fields.len() != 6 {
        return None;
    }
    let first = fields[0].chars().next()?;
    if !(first == '*' || first.is_ascii_digit()) {
        return None;
    }
    if !fields.iter().all(|field| token(field)) {
        return None;
    }
    Some(fields.join(" "))
}

fn now_millis() -> i64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

/// 近似 `Date.prototype.toLocaleString("en-US", { dateStyle: "full", timeStyle: "short" })`。
fn format_english_time(millis: i64) -> String {
    const WEEKDAYS: [&str; 7] = [
        "Sunday",
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
    ];
    const MONTHS: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    let days = millis.div_euclid(86_400_000);
    let millis_of_day = millis.rem_euclid(86_400_000);
    let (year, month, day) = civil_from_days(days);
    let weekday = (days + 4).rem_euclid(7) as usize;
    let minutes = millis_of_day / 60_000;
    let hour24 = minutes / 60;
    let minute = minutes % 60;
    let suffix = if hour24 < 12 { "AM" } else { "PM" };
    let hour12 = match hour24 % 12 {
        0 => 12,
        hour => hour,
    };
    format!(
        "{}, {} {}, {} at {}:{:02} {}",
        WEEKDAYS[weekday],
        MONTHS[(month - 1) as usize],
        day,
        year,
        hour12,
        minute,
        suffix
    )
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
