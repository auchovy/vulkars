// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 模型推理强度变体解析（对应 TS `Variant.resolve`）。
//!
//! 没有显式配置 variants 的模型按 provider package 推导可选档位与请求覆盖；
//! 每个档位写入的 `settings` / `body` 会被 `with_variant` 合并进最终请求。

use std::collections::BTreeMap;

use protocol::model::{ModelVariant, ProviderRequest};
use serde_json::{Value, json};

const EFFORTS: [&str; 3] = ["low", "medium", "high"];

/// 为没有显式配置变体的模型生成默认推理强度档位。
pub(crate) fn resolve(package: &str, model_id: &str, output_limit: u64) -> Vec<ModelVariant> {
    let name = package.strip_prefix("aisdk:").unwrap_or(package);
    if name.contains("/anthropic") {
        return anthropic(model_id, output_limit);
    }
    if name == "@vulkara/ai/providers/deepseek" {
        return deepseek();
    }
    openai_chat(&EFFORTS)
}

fn openai_chat(efforts: &[&str]) -> Vec<ModelVariant> {
    efforts
        .iter()
        .map(|effort| {
            let settings = map(&[("reasoningEffort", json!(effort))]);
            variant(effort, settings, BTreeMap::new())
        })
        .collect()
}

fn deepseek() -> Vec<ModelVariant> {
    ["low", "high", "max"]
        .into_iter()
        .map(|effort| {
            let settings = map(&[("reasoningEffort", json!(effort))]);
            let body = map(&[("thinking", json!({ "type": "enabled" }))]);
            variant(effort, settings, body)
        })
        .collect()
}

fn anthropic(model_id: &str, output_limit: u64) -> Vec<ModelVariant> {
    let Some((_, major, minor)) = claude_version(model_id) else {
        return Vec::new();
    };
    let manual = (major == 3 && minor == 7) || (major == 4 && minor < 6);
    if manual {
        return anthropic_budget(output_limit);
    }
    let values: &[&str] = if major == 4 && minor == 6 {
        &["low", "medium", "high", "max"]
    } else {
        &["low", "medium", "high", "xhigh", "max"]
    };
    values
        .iter()
        .map(|effort| {
            let body = map(&[
                (
                    "thinking",
                    json!({ "type": "adaptive", "display": "summarized" }),
                ),
                ("output_config", json!({ "effort": effort })),
            ]);
            variant(effort, BTreeMap::new(), body)
        })
        .collect()
}

fn anthropic_budget(output_limit: u64) -> Vec<ModelVariant> {
    let ceiling = if output_limit > 1 {
        output_limit.min(32_000)
    } else {
        16_000
    };
    let maximum = ceiling - 1;
    if maximum < 1024 {
        return Vec::new();
    }
    let high = ((maximum + 1) / 2).max(1024).min(maximum);
    [("high", high), ("max", maximum)]
        .into_iter()
        .map(|(effort, tokens)| {
            let body = map(&[(
                "thinking",
                json!({ "type": "enabled", "budget_tokens": tokens }),
            )]);
            variant(effort, BTreeMap::new(), body)
        })
        .collect()
}

/// 从 Claude 模型 ID 提取家族与主/次版本号。
fn claude_version(model_id: &str) -> Option<(&'static str, u32, u32)> {
    const FAMILIES: [&str; 5] = ["opus", "sonnet", "haiku", "fable", "mythos"];
    let lower = model_id.to_ascii_lowercase();
    let (family, start) = FAMILIES
        .iter()
        .find_map(|name| lower.find(name).map(|index| (*name, index + name.len())))?;
    let digits = lower[start..].trim_start_matches(|c: char| !c.is_ascii_digit());
    if digits.is_empty() {
        return None;
    }
    let mut parts = digits.split(|c: char| !c.is_ascii_digit());
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().and_then(|part| part.parse().ok()).unwrap_or(0);
    Some((family, major, minor))
}

fn map(pairs: &[(&str, Value)]) -> BTreeMap<String, Value> {
    pairs
        .iter()
        .map(|(key, value)| ((*key).to_owned(), value.clone()))
        .collect()
}

fn variant(
    id: &str,
    settings: BTreeMap<String, Value>,
    body: BTreeMap<String, Value>,
) -> ModelVariant {
    ModelVariant {
        id: id.to_owned(),
        overlays: ProviderRequest {
            settings,
            headers: BTreeMap::new(),
            body,
        },
    }
}
