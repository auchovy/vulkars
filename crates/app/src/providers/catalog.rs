// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 供应商目录、热门顺序、Console 分组、同步重试与模型去重（对应 `packages/app/src/providers/catalog/*`）。

use std::collections::{BTreeMap, HashSet};

/// 客户端推荐并置顶的供应商顺序（对应 `catalog/order.ts`）。
pub const POPULAR_PROVIDERS: [&str; 11] = [
    "opencode-go",
    "anthropic",
    "openai",
    "google",
    "deepseek",
    "github-copilot",
    "zhipuai",
    "alibaba",
    "alibaba-cn",
    "moonshotai",
    "moonshotai-cn",
];

pub fn is_popular_provider(id: &str) -> bool {
    POPULAR_PROVIDERS.contains(&id)
}

/// 置顶供应商按顺序排前，其余供应商并列排在最后。
pub fn provider_rank(id: &str) -> usize {
    POPULAR_PROVIDERS
        .iter()
        .position(|item| *item == id)
        .unwrap_or(usize::MAX)
}

/// 冷启动时目录同步的重试参数（对应 `catalog/sync.ts`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SyncRetryPolicy {
    pub attempts: u32,
    pub delay_ms: u64,
    pub max_delay_ms: u64,
}

pub const SYNC_WHILE_BOOTING: SyncRetryPolicy = SyncRetryPolicy {
    attempts: 12,
    delay_ms: 1_000,
    max_delay_ms: 5_000,
};

/// 503 / 服务暂不可用时重试；其余错误立刻放弃。
pub fn is_service_unavailable_error(message: &str) -> bool {
    let lower = message.to_lowercase();

    lower.contains("503") || lower.contains("service unavailable") || lower.contains("暂不可用")
}

pub fn sync_should_retry(message: &str, attempt: u32, policy: SyncRetryPolicy) -> bool {
    attempt < policy.attempts && is_service_unavailable_error(message)
}

/// 下一次重试的退避时间：指数增长并封顶 `max_delay_ms`。
pub fn sync_retry_delay(attempt: u32, policy: SyncRetryPolicy) -> u64 {
    let shift = attempt.min(16);
    policy
        .delay_ms
        .saturating_mul(1u64 << shift)
        .min(policy.max_delay_ms)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProviderInfo {
    pub id: String,
    pub name: String,
    pub integration_id: Option<String>,
}

impl ProviderInfo {
    pub fn new(id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            integration_id: None,
        }
    }

    pub fn with_integration(mut self, integration_id: impl Into<String>) -> Self {
        self.integration_id = Some(integration_id.into());
        self
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConsoleProviderGroup {
    pub root: ProviderInfo,
    pub workspace: String,
    pub prefix: String,
    pub providers: Vec<ProviderInfo>,
}

/// 找出当前 Console 工作区托管的那组供应商，其余直接连接的供应商不归入其中。
pub fn console_provider_group(providers: &[ProviderInfo]) -> Option<ConsoleProviderGroup> {
    let root = providers
        .iter()
        .find(|provider| {
            provider.id == "opencode" && provider.integration_id.as_deref() == Some("opencode")
        })?
        .clone();
    let suffix = " / OpenCode";

    if !root.name.ends_with(suffix) {
        return None;
    }

    let workspace = root.name[..root.name.len() - suffix.len()]
        .trim()
        .to_string();

    if workspace.is_empty() {
        return None;
    }

    let prefix = format!("{workspace} / ");
    let grouped = providers
        .iter()
        .filter(|provider| {
            provider.integration_id.as_deref() == Some("opencode")
                && provider.name.starts_with(&prefix)
        })
        .cloned()
        .collect();

    Some(ConsoleProviderGroup {
        root,
        workspace,
        prefix,
        providers: grouped,
    })
}

pub fn console_provider_name(group: &ConsoleProviderGroup, name: &str) -> String {
    name.strip_prefix(&group.prefix).unwrap_or(name).to_string()
}

#[derive(Clone, Debug, PartialEq)]
pub struct ModelCost {
    pub input: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ModelInfo {
    pub id: String,
    pub provider_id: String,
    pub name: String,
    pub family: Option<String>,
    pub release_date: String,
    pub cost: Option<ModelCost>,
    pub variants: Vec<String>,
    pub enabled: bool,
    pub status: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ModelKey {
    pub provider_id: String,
    pub model_id: String,
}

impl ModelKey {
    pub fn new(provider_id: impl Into<String>, model_id: impl Into<String>) -> Self {
        Self {
            provider_id: provider_id.into(),
            model_id: model_id.into(),
        }
    }

    /// 模型选择的持久化 key：`providerID:modelID`。
    pub fn key(&self) -> String {
        format!("{}:{}", self.provider_id, self.model_id)
    }

    /// 模型变体的持久化 key：`providerID/modelID`。
    pub fn variant_key(&self) -> String {
        format!("{}/{}", self.provider_id, self.model_id)
    }
}

/// Vulkara 免费模型：`opencode` 下没有 cost 或 input 为 0 的模型。
pub fn is_free_model(model: &ModelInfo, provider_id: &str) -> bool {
    provider_id == "opencode"
        && model
            .cost
            .as_ref()
            .map_or(true, |cost| cost.input == Some(0.0))
}

/// 每个供应商内，按「family + 是否免费」分组，各取 release_date 最新的一项；
/// 日期相同保留先列出者。
pub fn latest_models(models: &[ModelInfo]) -> Vec<ModelKey> {
    let mut provider_order: Vec<String> = Vec::new();
    let mut by_provider: BTreeMap<String, Vec<&ModelInfo>> = BTreeMap::new();

    for model in models {
        if !by_provider.contains_key(&model.provider_id) {
            provider_order.push(model.provider_id.clone());
        }
        by_provider
            .entry(model.provider_id.clone())
            .or_default()
            .push(model);
    }

    let mut result = Vec::new();

    for provider_id in provider_order {
        let Some(group) = by_provider.get(&provider_id) else {
            continue;
        };
        let mut family_order: Vec<String> = Vec::new();
        let mut by_family: BTreeMap<String, Vec<&ModelInfo>> = BTreeMap::new();

        for model in group {
            let family = format!(
                "{}:{}",
                model.family.as_deref().unwrap_or("undefined"),
                is_free_model(model, &provider_id)
            );

            if !by_family.contains_key(&family) {
                family_order.push(family.clone());
            }
            by_family.entry(family).or_default().push(model);
        }

        for family in family_order {
            let Some(family_group) = by_family.get(&family) else {
                continue;
            };
            let mut best = family_group[0];

            for model in family_group.iter().skip(1) {
                if model.release_date > best.release_date {
                    best = model;
                }
            }

            result.push(ModelKey::new(best.provider_id.clone(), best.id.clone()));
        }
    }

    result
}

/// 按 `providerID:modelID` 去重，保留首次出现的顺序。
pub fn unique_models(models: &[ModelKey]) -> Vec<ModelKey> {
    let mut seen = HashSet::new();

    models
        .iter()
        .filter(|model| seen.insert(model.key()))
        .cloned()
        .collect()
}

/// 供应商目录列表按置顶顺序稳定排序。
pub fn sort_providers(providers: &[ProviderInfo]) -> Vec<ProviderInfo> {
    let mut indexed = providers
        .iter()
        .enumerate()
        .map(|(index, provider)| (index, provider_rank(&provider.id), provider))
        .collect::<Vec<_>>();

    indexed.sort_by(|left, right| left.1.cmp(&right.1).then(left.0.cmp(&right.0)));
    indexed
        .into_iter()
        .map(|(_, _, provider)| provider.clone())
        .collect()
}

pub fn demo_providers() -> Vec<ProviderInfo> {
    vec![
        ProviderInfo::new("openai", "OpenAI"),
        ProviderInfo::new("anthropic", "Anthropic"),
        ProviderInfo::new("opencode-go", "OpenCode Go"),
        ProviderInfo::new("opencode", "Anomaly / OpenCode").with_integration("opencode"),
        ProviderInfo::new("console-openai", "Anomaly / OpenAI").with_integration("opencode"),
    ]
}

pub fn demo_models() -> Vec<ModelInfo> {
    vec![
        ModelInfo {
            id: "gpt-5.2".to_string(),
            provider_id: "openai".to_string(),
            name: "GPT-5.2".to_string(),
            family: Some("gpt-5".to_string()),
            release_date: "2026-01-15".to_string(),
            cost: Some(ModelCost { input: Some(2.0) }),
            variants: vec!["low".to_string(), "high".to_string(), "xhigh".to_string()],
            enabled: true,
            status: None,
        },
        ModelInfo {
            id: "gpt-5.1".to_string(),
            provider_id: "openai".to_string(),
            name: "GPT-5.1".to_string(),
            family: Some("gpt-5".to_string()),
            release_date: "2025-11-01".to_string(),
            cost: Some(ModelCost { input: Some(2.0) }),
            variants: vec!["low".to_string(), "high".to_string()],
            enabled: true,
            status: None,
        },
        ModelInfo {
            id: "claude-sonnet-4".to_string(),
            provider_id: "anthropic".to_string(),
            name: "Claude Sonnet 4 (latest)".to_string(),
            family: Some("claude".to_string()),
            release_date: "2025-09-30".to_string(),
            cost: Some(ModelCost { input: Some(3.0) }),
            variants: vec!["low".to_string(), "high".to_string()],
            enabled: true,
            status: None,
        },
        ModelInfo {
            id: "big-pickle".to_string(),
            provider_id: "opencode".to_string(),
            name: "Big Pickle".to_string(),
            family: Some("pickle".to_string()),
            release_date: "2024-01-01".to_string(),
            cost: None,
            variants: Vec::new(),
            enabled: true,
            status: None,
        },
        ModelInfo {
            id: "pickle-pro".to_string(),
            provider_id: "opencode".to_string(),
            name: "Pickle Pro".to_string(),
            family: Some("pickle".to_string()),
            release_date: "2025-06-01".to_string(),
            cost: Some(ModelCost { input: Some(1.0) }),
            variants: Vec::new(),
            enabled: true,
            status: None,
        },
    ]
}
