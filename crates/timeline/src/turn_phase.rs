// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 轮次阶段状态机、错误文案解包与限额重置时间解析。
//!
//! 对应 `packages/session-ui/src/timeline/turn-phase-machine.ts`，以及
//! `packages/session-ui/src/timeline/projection.ts` 中的错误与限额辅助逻辑。

use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::LazyLock;

use crate::detail::TimelinePlacement;
use crate::message::{MessageTime, SessionError, SessionStatusKind};
use crate::row::PartRef;

const MAX_RETRY_AFTER_MS: i64 = 45 * 86_400_000;
const MAX_DATE_MS: f64 = 8_640_000_000_000_000.0;

static RESETS_AT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#""resetsAt"\s*:\s*"([^"]+)""#).unwrap());
static ISO_DATE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^(\d{4})-(\d{2})-(\d{2})[T ](\d{2}):(\d{2})(?::(\d{2})(?:\.(\d+))?)?(?:([Zz])|([+-])(\d{2}):?(\d{2}))$",
    )
    .unwrap()
});

/// 用量/预算限制的种类。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TurnLimitKind {
    FreeLimit,
    GoLimit,
    BudgetLimit,
    ModelBudgetLimit,
}

/// 失败轮次展示的错误信息。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TurnErrorInfo {
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<TurnLimitKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reset_at: Option<i64>,
}

/// 重试等待信息。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TurnRetry {
    pub attempt: u32,
    pub message: String,
    pub next: i64,
}

/// 推理片段在阶段中的位置。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StepReasoning {
    #[serde(rename = "ref")]
    pub reference: PartRef,
    pub placement: TimelinePlacement,
}

/// 一步执行记录的错误事件。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StepError {
    Interrupted,
    Failed(TurnErrorInfo),
}

/// 轮次阶段事件。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TurnPhaseEvent {
    Started {
        live: bool,
    },
    Step {
        active: bool,
        session: SessionStatusKind,
        completed: bool,
        reasoning: Option<StepReasoning>,
        retry: Option<TurnRetry>,
        error: Option<StepError>,
    },
    IdleFailed {
        error: TurnErrorInfo,
    },
}

/// 一轮当前所处的阶段。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum TurnPhase {
    Idle,
    Working,
    Thinking {
        #[serde(rename = "ref")]
        reference: PartRef,
        placement: TimelinePlacement,
    },
    Retrying {
        attempt: u32,
        message: String,
        next: i64,
    },
    Failed {
        error: TurnErrorInfo,
    },
    Interrupted,
}

impl TurnPhase {
    /// 稳定不变的 idle 阶段。
    pub fn idle() -> Self {
        Self::Idle
    }
}

/// 从阶段派生的只读视图。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TurnPhaseView {
    pub live: bool,
    pub settled: bool,
    pub hide_copy: bool,
    pub separate_thinking_ref: Option<PartRef>,
    pub streaming_reasoning_ref: Option<PartRef>,
    pub retry: Option<TurnRetry>,
    pub error: Option<TurnErrorInfo>,
}

/// 根据事件推进轮次阶段。
pub fn transition_turn_phase(state: &TurnPhase, event: &TurnPhaseEvent) -> TurnPhase {
    match event {
        TurnPhaseEvent::Started { live } => {
            if *live {
                TurnPhase::Working
            } else {
                TurnPhase::Idle
            }
        }
        TurnPhaseEvent::IdleFailed { error } => TurnPhase::Failed {
            error: error.clone(),
        },
        TurnPhaseEvent::Step {
            active,
            session,
            completed,
            reasoning,
            retry,
            error,
        } => step_transition(
            state, *active, *session, *completed, reasoning, retry, error,
        ),
    }
}

fn step_transition(
    state: &TurnPhase,
    active: bool,
    session: SessionStatusKind,
    completed: bool,
    reasoning: &Option<StepReasoning>,
    retry: &Option<TurnRetry>,
    error: &Option<StepError>,
) -> TurnPhase {
    if active {
        if let Some(retry) = retry {
            return TurnPhase::Retrying {
                attempt: retry.attempt,
                message: retry.message.clone(),
                next: retry.next,
            };
        }
    }
    if let Some(error) = error {
        return match error {
            StepError::Interrupted => TurnPhase::Interrupted,
            StepError::Failed(info) => TurnPhase::Failed {
                error: info.clone(),
            },
        };
    }
    if !active || session == SessionStatusKind::Idle {
        return TurnPhase::Idle;
    }
    if session == SessionStatusKind::Busy && !completed {
        if let Some(reasoning) = reasoning {
            if reasoning.placement != TimelinePlacement::Hidden {
                if let TurnPhase::Thinking {
                    reference,
                    placement,
                } = state
                {
                    if *placement == reasoning.placement && *reference == reasoning.reference {
                        return state.clone();
                    }
                }
                return TurnPhase::Thinking {
                    reference: reasoning.reference.clone(),
                    placement: reasoning.placement,
                };
            }
        }
    }
    TurnPhase::Working
}

/// 把阶段转换成展示层需要的布尔与可选字段。
pub fn view_turn_phase(state: &TurnPhase) -> TurnPhaseView {
    let live = matches!(state, TurnPhase::Working | TurnPhase::Thinking { .. });
    let settled = matches!(
        state,
        TurnPhase::Idle | TurnPhase::Failed { .. } | TurnPhase::Interrupted
    );
    let hide_copy = live || matches!(state, TurnPhase::Retrying { .. });
    let separate_thinking_ref = match state {
        TurnPhase::Thinking {
            reference,
            placement,
        } if *placement == TimelinePlacement::Separate => Some(reference.clone()),
        _ => None,
    };
    let streaming_reasoning_ref = match state {
        TurnPhase::Thinking { reference, .. } => Some(reference.clone()),
        _ => None,
    };
    let retry = match state {
        TurnPhase::Retrying {
            attempt,
            message,
            next,
        } => Some(TurnRetry {
            attempt: *attempt,
            message: message.clone(),
            next: *next,
        }),
        _ => None,
    };
    let error = match state {
        TurnPhase::Failed { error } => Some(error.clone()),
        _ => None,
    };
    TurnPhaseView {
        live,
        settled,
        hide_copy,
        separate_thinking_ref,
        streaming_reasoning_ref,
        retry,
        error,
    }
}

/// 两个阶段是否等价；使用值比较。
pub fn same_turn_phase(left: &TurnPhase, right: &TurnPhase) -> bool {
    left == right
}

/// 错误类型是否表示中断/中止。
pub fn is_interrupted_error(error: &SessionError) -> bool {
    let kind = error.kind.to_lowercase();
    kind.contains("abort") || kind.contains("interrupt")
}

/// 单个限额信息的解析结果。
struct LimitInfo {
    kind: TurnLimitKind,
    reset_at: Option<i64>,
}

fn usage_limit(error: &SessionError, time: &MessageTime) -> Option<LimitInfo> {
    let kind = match error.kind.as_str() {
        "provider.free-limit" => TurnLimitKind::FreeLimit,
        "provider.go-limit" => TurnLimitKind::GoLimit,
        _ => return None,
    };
    let reset_at = error.retry_after_ms.and_then(|delay| {
        let base = time.completed.unwrap_or(time.created);
        if !(0..=MAX_RETRY_AFTER_MS).contains(&delay) {
            return None;
        }
        let total = base as f64 + delay as f64;
        if !total.is_finite() || total.abs() > MAX_DATE_MS {
            return None;
        }
        Some(base.saturating_add(delay))
    });
    Some(LimitInfo { kind, reset_at })
}

fn budget_limit(error: &SessionError) -> Option<LimitInfo> {
    let kind = match error.kind.as_str() {
        "provider.budget-limit" => TurnLimitKind::BudgetLimit,
        "provider.model-budget-limit" => TurnLimitKind::ModelBudgetLimit,
        _ => return None,
    };
    let body = error
        .response
        .as_ref()
        .map(|response| response.body.as_str())
        .unwrap_or("");
    let reset_at = RESETS_AT
        .captures(body)
        .and_then(|captures| captures.get(1))
        .and_then(|capture| parse_date_ms(capture.as_str()));
    Some(LimitInfo { kind, reset_at })
}

/// 构造失败展示所需的文本、限额类型与重置时间。
pub fn error_info(error: &SessionError, time: &MessageTime) -> TurnErrorInfo {
    let text = unwrap_error_message(&error.message);
    let limit = usage_limit(error, time).or_else(|| budget_limit(error));
    match limit {
        Some(limit) => TurnErrorInfo {
            text,
            kind: Some(limit.kind),
            reset_at: limit.reset_at,
        },
        None => TurnErrorInfo {
            text,
            kind: None,
            reset_at: None,
        },
    }
}

fn parse_json(value: &str) -> Option<Value> {
    serde_json::from_str::<Value>(value).ok()
}

fn read_json(value: &str) -> Option<Value> {
    let first = parse_json(value)?;
    match first {
        Value::String(inner) => parse_json(inner.trim()),
        other => Some(other),
    }
}

struct ErrorEnvelope {
    error: Option<Value>,
    message: Option<String>,
}

struct ErrorDetails {
    kind: Option<String>,
    message: Option<String>,
    code: Option<String>,
}

fn decode_envelope(value: &Value) -> Option<ErrorEnvelope> {
    let object = value.as_object()?;
    let error = object.get("error").cloned();
    let message = object
        .get("message")
        .and_then(Value::as_str)
        .map(ToString::to_string);
    Some(ErrorEnvelope { error, message })
}

fn decode_error_details(value: Option<&Value>) -> Option<ErrorDetails> {
    let object = value?.as_object()?;
    let string_field = |key: &str| {
        object
            .get(key)
            .and_then(Value::as_str)
            .map(ToString::to_string)
    };
    Some(ErrorDetails {
        kind: string_field("type"),
        message: string_field("message"),
        code: string_field("code"),
    })
}

/// 解开服务端错误信息里嵌套的 JSON 信封，得到可读文本。
pub fn unwrap_error_message(message: &str) -> String {
    let text = message.strip_prefix("Error:").unwrap_or(message).trim();
    let whole = read_json(text);
    let start = text.find('{');
    let end = text.rfind('}');
    let json = if whole.is_none() {
        match (start, end) {
            (Some(start), Some(end)) if end > start => read_json(&text[start..=end]),
            _ => None,
        }
    } else {
        whole
    };
    let Some(json) = json else {
        return message.to_string();
    };
    let Some(envelope) = decode_envelope(&json) else {
        return message.to_string();
    };
    if let Some(error) = decode_error_details(envelope.error.as_ref()) {
        let kind = error.kind.filter(|value| !value.is_empty());
        let detail_message = error.message.filter(|value| !value.is_empty());
        if let (Some(kind), Some(detail_message)) = (kind.clone(), detail_message.clone()) {
            return format!("{kind}: {detail_message}");
        }
        if let Some(detail_message) = detail_message {
            return detail_message;
        }
        if let Some(kind) = kind {
            return kind;
        }
        if let Some(code) = error.code.filter(|value| !value.is_empty()) {
            return code;
        }
    }
    if let Some(envelope_message) = envelope
        .message
        .filter(|value| !value.is_empty())
    {
        return envelope_message;
    }
    if let Some(Value::String(error_text)) = envelope.error.as_ref() {
        if !error_text.is_empty() {
            return error_text.clone();
        }
    }
    message.to_string()
}

fn is_leap_year(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn days_in_month(year: i64, month: i64) -> i64 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap_year(year) {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let year_of_era = year - era * 400;
    let adjusted_month = if month > 2 { month - 3 } else { month + 9 };
    let day_of_year = (153 * adjusted_month + 2) / 5 + day - 1;
    let day_of_era =
        year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

fn parse_date_ms(input: &str) -> Option<i64> {
    let captures = ISO_DATE.captures(input.trim())?;
    let parse = |index: usize| -> Option<i64> {
        captures.get(index).and_then(|value| value.as_str().parse::<i64>().ok())
    };
    let year = parse(1)?;
    let month = parse(2)?;
    let day = parse(3)?;
    let hour = parse(4)?;
    let minute = parse(5)?;
    let second = parse(6).unwrap_or(0);
    let millis = captures
        .get(7)
        .and_then(|value| {
            let digits = value.as_str();
            let mut padded = digits.chars().take(3).collect::<String>();
            while padded.len() < 3 {
                padded.push('0');
            }
            padded.parse::<i64>().ok()
        })
        .unwrap_or(0);
    if !(1..=12).contains(&month)
        || !(1..=days_in_month(year, month)).contains(&day)
        || !(0..=23).contains(&hour)
        || !(0..=59).contains(&minute)
        || !(0..=59).contains(&second)
    {
        return None;
    }
    let offset_minutes = if captures.get(8).is_some() {
        0
    } else {
        let sign = if captures.get(9).and_then(|value| value.as_str()) == Some("-") {
            -1
        } else {
            1
        };
        let offset_hour = parse(10)?;
        let offset_minute = parse(11)?;
        if offset_hour > 23 || offset_minute > 59 {
            return None;
        }
        sign * (offset_hour * 60 + offset_minute)
    };
    let days = days_from_civil(year, month, day);
    let total_ms = days
        .saturating_mul(86_400_000)
        .saturating_add(
            hour * 3_600_000
                + minute * 60_000
                + second * 1_000
                + millis
                - offset_minutes * 60_000,
        );
    let total = total_ms as f64;
    if !total.is_finite() || total.abs() > MAX_DATE_MS {
        return None;
    }
    Some(total_ms)
}
