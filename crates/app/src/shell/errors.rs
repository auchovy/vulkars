// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 错误页描述与状态码解析（对应 `packages/app/src/shell/errors/description.ts`）。

use std::collections::BTreeSet;

use serde_json::Value;

pub const ERROR_DESCRIPTION_KEY: &str = "error.page.description";
pub const LOCAL_SERVER_STARTUP_DESCRIPTION_KEY: &str =
    "error.page.description.localServerStartup";

/// 本地服务启动失败要显示专门的说明文案，其余错误走通用描述。
pub fn error_description_key(error: &Value) -> &'static str {
    match error.get("localServerStartup").and_then(Value::as_bool) {
        Some(true) => LOCAL_SERVER_STARTUP_DESCRIPTION_KEY,
        _ => ERROR_DESCRIPTION_KEY,
    }
}

/// 从错误对象或其 `cause`/`data` 链里找第一个合法的 HTTP 状态码。
pub fn error_status(error: &Value) -> Option<u16> {
    let mut seen = BTreeSet::new();
    visit_error_status(error, &mut seen)
}

fn visit_error_status(value: &Value, seen: &mut BTreeSet<usize>) -> Option<u16> {
    let object = value.as_object()?;
    let pointer = value as *const Value as usize;
    if !seen.insert(pointer) {
        return None;
    }
    for key in ["status", "statusCode"] {
        if let Some(status) = object.get(key).and_then(Value::as_f64) {
            // 只有 100..=599 的整数才算 HTTP 状态码；无效值继续检查下一个字段。
            if status.fract() == 0.0 && (100.0..=599.0).contains(&status) {
                return Some(status as u16);
            }
        }
    }
    if let Some(cause) = object.get("cause") {
        if let Some(status) = visit_error_status(cause, seen) {
            return Some(status);
        }
    }
    if let Some(data) = object.get("data") {
        if let Some(status) = visit_error_status(data, seen) {
            return Some(status);
        }
    }
    None
}
