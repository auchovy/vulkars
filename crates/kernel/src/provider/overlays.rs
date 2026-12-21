// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! provider 覆盖项合并（对应 TS `Provider.mergeOverlay` / `mergeHeaders` / `modelSettings`）。

use std::collections::BTreeMap;

use protocol::model::Compatibility;
use serde_json::Value;

/// 深合并 `settings` 或 `body`：对象逐层合并，其余值以后者为准。
pub(crate) fn merge_overlay(
    base: &BTreeMap<String, Value>,
    overlay: &BTreeMap<String, Value>,
) -> BTreeMap<String, Value> {
    let mut merged = base.clone();
    for (key, value) in overlay {
        match merged.remove(key) {
            Some(existing) => {
                merged.insert(key.clone(), merge_json(existing, value.clone()));
            }
            None => {
                merged.insert(key.clone(), value.clone());
            }
        }
    }
    merged
}

pub(crate) fn merge_json(base: Value, overlay: Value) -> Value {
    match (base, overlay) {
        (Value::Object(base), Value::Object(overlay)) => {
            let mut merged = base;
            for (key, value) in overlay {
                match merged.remove(&key) {
                    Some(existing) => {
                        merged.insert(key, merge_json(existing, value));
                    }
                    None => {
                        merged.insert(key, value);
                    }
                }
            }
            Value::Object(merged)
        }
        (_, overlay) => overlay,
    }
}

/// 请求头大小写不敏感合并；同名时保留 overlay 的键名与值。
pub(crate) fn merge_headers(
    base: &BTreeMap<String, String>,
    overlay: &BTreeMap<String, String>,
) -> BTreeMap<String, String> {
    let mut merged: BTreeMap<String, (String, String)> = BTreeMap::new();
    for (key, value) in base {
        merged.insert(key.to_ascii_lowercase(), (key.clone(), value.clone()));
    }
    for (key, value) in overlay {
        merged.insert(key.to_ascii_lowercase(), (key.clone(), value.clone()));
    }
    merged
        .into_values()
        .map(|(key, value)| (key, value))
        .collect()
}

/// provider 设置里只属于 provider 层的键；模型继承时去掉它们。
const PROVIDER_ONLY_SETTINGS: [&str; 4] = ["timeout", "headerTimeout", "chunkTimeout", "transport"];

/// 模型可从 provider 继承的设置（对应 TS `Provider.modelSettings`）。
pub(crate) fn model_settings(
    settings: &BTreeMap<String, Value>,
) -> BTreeMap<String, Value> {
    settings
        .iter()
        .filter(|(key, _)| !PROVIDER_ONLY_SETTINGS.contains(&key.as_str()))
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect()
}

/// 合并两个可选兼容性覆盖；字段逐个以 overlay 为准。
pub(crate) fn merge_compatibility(
    base: Option<Compatibility>,
    overlay: Option<Compatibility>,
) -> Option<Compatibility> {
    match (base, overlay) {
        (None, None) => None,
        (base, overlay) => {
            let base = base.unwrap_or_default();
            let overlay = overlay.unwrap_or_default();
            Some(Compatibility {
                reasoning_field: overlay.reasoning_field.or(base.reasoning_field),
                require_reasoning: overlay.require_reasoning.or(base.require_reasoning),
                max_tokens_field: overlay.max_tokens_field.or(base.max_tokens_field),
                require_finish_reason: overlay
                    .require_finish_reason
                    .or(base.require_finish_reason),
                require_assistant_after_tool: overlay
                    .require_assistant_after_tool
                    .or(base.require_assistant_after_tool),
                supports_prompt_cache_key: overlay
                    .supports_prompt_cache_key
                    .or(base.supports_prompt_cache_key),
                stream_usage: overlay.stream_usage.or(base.stream_usage),
                cache_format: overlay.cache_format.or(base.cache_format),
                supports_thinking_block_binding: overlay
                    .supports_thinking_block_binding
                    .or(base.supports_thinking_block_binding),
                supports_effort_updates: overlay
                    .supports_effort_updates
                    .or(base.supports_effort_updates),
                media_input: overlay.media_input.or(base.media_input),
            })
        }
    }
}

/// provider 默认的响应头超时（5 分钟）。
pub(crate) const DEFAULT_HEADER_TIMEOUT_MS: u64 = 300_000;
/// provider 默认的流分块超时（15 分钟）。
pub(crate) const DEFAULT_CHUNK_TIMEOUT_MS: u64 = 900_000;

/// 读取设置里的毫秒超时；`false` 或非法值视为未设置。
pub(crate) fn duration_ms(settings: &BTreeMap<String, Value>, key: &str) -> Option<u64> {
    settings.get(key).and_then(|value| match value {
        Value::Number(number) => number
            .as_u64()
            .or_else(|| number.as_f64().filter(|ms| *ms >= 0.0).map(|ms| ms as u64)),
        _ => None,
    })
}
