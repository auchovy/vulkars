// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 应用层通用时间工具：毫秒时间戳、公历日期换算与相对时间展示。

use std::time::{SystemTime, UNIX_EPOCH};

/// 当前 Unix 毫秒时间戳。
pub(crate) fn now_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or_default()
}

/// 把 Unix 天数换算为公历 `(年, 月, 日)`。
///
/// 使用 Howard Hinnant 的 `civil_from_days` 算法。
pub(crate) fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// 把公历 `(年, 月, 日)` 换算为 Unix 天数。
///
/// 使用 Howard Hinnant 的 `days_from_civil` 算法。
pub(crate) fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let yoe = year - era * 400;
    let month_prime = if month > 2 { month - 3 } else { month + 9 };
    let doy = (153 * month_prime + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// 相对时间：一周内保持口语描述，更早显示日期时间。
pub(crate) fn relative_time(at: i64, now: i64) -> String {
    let delta = (now - at).max(0);
    if at <= 0 {
        return "从未".to_string();
    }
    if delta < 60_000 {
        return "刚刚".to_string();
    }
    if delta < 3_600_000 {
        return format!("{} 分钟前", delta / 60_000);
    }
    if delta < 86_400_000 {
        return format!("{} 小时前", delta / 3_600_000);
    }
    if delta < 7 * 86_400_000 {
        return format!("{} 天前", delta / 86_400_000);
    }
    format_time(at)
}

/// 本地日期时间（`M月D日 HH:mm`）。
pub(crate) fn format_time(at: i64) -> String {
    if at <= 0 {
        return "—".to_string();
    }
    let days = at.div_euclid(86_400_000);
    let millis_in_day = at.rem_euclid(86_400_000);
    let (_, month, day) = civil_from_days(days);
    let minutes = millis_in_day / 60_000;
    let hour = minutes / 60;
    let minute = minutes % 60;
    format!("{month}月{day}日 {hour:02}:{minute:02}")
}
