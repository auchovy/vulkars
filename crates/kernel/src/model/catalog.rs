// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 模型目录（对应 TS `Model.Service` 的 `read` 与查询接口）。

use std::collections::{BTreeMap, BTreeSet};

use protocol::model::{ModelInfo, ModelRef, ModelStatus, ProviderId};

use crate::provider::ProviderCatalog;
use ai::overlays::{merge_compatibility, merge_headers, merge_overlay, model_settings};

use super::variant;

const SMALL_FAMILIES: [&str; 4] = [
    "gpt-luna",
    "gemini-flash-lite",
    "gemini-flash",
    "claude-haiku",
];

/// 某个位置下可用的模型快照。
#[derive(Clone, Debug, Default)]
pub(crate) struct ModelCatalog {
    providers: BTreeMap<ProviderId, BTreeMap<String, ModelInfo>>,
    available: Vec<ModelInfo>,
    other: BTreeMap<String, Vec<ModelInfo>>,
    requested_default: Option<ModelRef>,
}

impl ModelCatalog {
    /// 从 provider 快照构建模型目录；`requested_default` 来自配置的默认模型。
    pub(crate) fn build(providers: &ProviderCatalog, requested_default: Option<ModelRef>) -> Self {
        let mut chat: BTreeMap<ProviderId, BTreeMap<String, ModelInfo>> = BTreeMap::new();
        let mut other: BTreeMap<String, Vec<ModelInfo>> = BTreeMap::new();

        for provider_id in &providers.available {
            let Some(record) = providers.records.get(provider_id) else {
                continue;
            };
            let provider = &record.info;
            for model in record.models.values() {
                let mut merged = model.clone();
                merged.provider_id = provider.id.clone();
                if let Some(canonical) = &provider.canonical {
                    merged.canonical = Some(canonical.clone());
                }
                merged.package = model.package.clone().or_else(|| provider.package.clone());
                merged.compatibility = merge_compatibility(
                    provider.compatibility.clone(),
                    model.compatibility.clone(),
                );
                merged.overlays.settings = merge_overlay(
                    &model_settings(&provider.overlays.settings),
                    &model_settings(&model.overlays.settings),
                );
                merged.overlays.headers =
                    merge_headers(&provider.overlays.headers, &model.overlays.headers);
                merged.overlays.body = merge_overlay(&provider.overlays.body, &model.overlays.body);
                if merged.variants.is_empty() {
                    if let Some(package) = merged.package.clone() {
                        let model_id = if merged.model_id.is_empty() {
                            merged.id.clone()
                        } else {
                            merged.model_id.clone()
                        };
                        merged.variants =
                            variant::resolve(&package, &model_id, merged.limit.output);
                    }
                }

                // 该提供商不提供的模型类型不可被选择器、默认值或解析器触达。
                if ai::providers::filters_zero_cost_models(provider.id.as_str())
                    && !merged.cost.iter().any(|cost| cost.input > 0.0)
                {
                    continue;
                }

                let kind = merged.kind.clone().unwrap_or_else(|| "chat".to_owned());
                if kind != "chat" {
                    if merged.enabled {
                        other.entry(kind).or_default().push(merged);
                    }
                    continue;
                }
                chat.entry(provider.id.clone())
                    .or_default()
                    .insert(merged.id.clone(), merged);
            }
        }

        let mut all: Vec<ModelInfo> = chat
            .values()
            .flat_map(|models| models.values().cloned())
            .collect();
        sort_by_release(&mut all);
        for models in other.values_mut() {
            sort_by_release(models);
        }
        let available = all.iter().filter(|model| model.enabled).cloned().collect();

        Self {
            providers: chat,
            available,
            other,
            requested_default,
        }
    }

    pub(crate) fn requested_default(&self) -> Option<&ModelRef> {
        self.requested_default.as_ref()
    }

    pub(crate) fn get(&self, provider_id: &ProviderId, model_id: &str) -> Option<&ModelInfo> {
        self.providers
            .get(provider_id)
            .and_then(|models| models.get(model_id))
    }

    /// `Model.available(types)`：省略或空列表返回聊天模型；指定类型时按类型去重去重取。
    pub(crate) fn available(&self, types: Option<&[String]>) -> Vec<ModelInfo> {
        match types {
            None => self.available.clone(),
            Some(types) if types.is_empty() => self.available.clone(),
            Some(types) => {
                let mut seen = BTreeSet::new();
                let mut result = Vec::new();
                for kind in types {
                    if !seen.insert(kind.clone()) {
                        continue;
                    }
                    if kind == "chat" {
                        result.extend(self.available.iter().cloned());
                    } else if let Some(models) = self.other.get(kind) {
                        result.extend(models.iter().cloned());
                    }
                }
                result
            }
        }
    }

    /// `Model.default()`：已配置且启用的默认模型优先，否则取首个支持文本的可用模型。
    pub(crate) fn default(&self) -> Option<&ModelInfo> {
        self.pick_default(|_| true)
    }

    /// 在给定提供商集合内选默认模型。
    pub(crate) fn default_in(&self, providers: &BTreeSet<ProviderId>) -> Option<&ModelInfo> {
        self.pick_default(|provider| providers.contains(provider))
    }

    /// `Model.available(types)` 的提供商过滤版本。
    pub(crate) fn available_in(
        &self,
        types: Option<&[String]>,
        providers: &BTreeSet<ProviderId>,
    ) -> Vec<ModelInfo> {
        self.available(types)
            .into_iter()
            .filter(|model| providers.contains(&model.provider_id))
            .collect()
    }

    fn pick_default(&self, allowed: impl Fn(&ProviderId) -> bool) -> Option<&ModelInfo> {
        if let Some(model) = self.requested_default_model(&allowed) {
            return Some(model);
        }
        self.available
            .iter()
            .find(|model| allowed(&model.provider_id) && supports_text(model))
    }

    fn requested_default_model(
        &self,
        allowed: &impl Fn(&ProviderId) -> bool,
    ) -> Option<&ModelInfo> {
        let requested = self.requested_default.as_ref()?;
        if !allowed(&requested.provider) {
            return None;
        }
        let model = self.get(&requested.provider, &requested.model)?;
        model.enabled.then_some(model)
    }

    /// `Model.small(providerID)`：按家族优先顺序找活跃文本小模型。
    pub(crate) fn small(&self, provider_id: &ProviderId) -> Option<&ModelInfo> {
        let models: Vec<&ModelInfo> = self
            .available
            .iter()
            .filter(|model| {
                &model.provider_id == provider_id
                    && model.status == ModelStatus::Active
                    && model
                        .capabilities
                        .input
                        .iter()
                        .any(|item| item.starts_with("text"))
                    && model
                        .capabilities
                        .output
                        .iter()
                        .any(|item| item.starts_with("text"))
            })
            .collect();
        SMALL_FAMILIES.iter().find_map(|family| {
            models
                .iter()
                .find(|model| model.family.as_deref() == Some(*family))
                .copied()
        })
    }
}

/// 模型能力是否支持文本输入与输出（空列表表示未声明，视为允许）。
pub(crate) fn supports_text(model: &ModelInfo) -> bool {
    let input = model.capabilities.input.is_empty()
        || model
            .capabilities
            .input
            .iter()
            .any(|item| item.starts_with("text"));
    let output = model.capabilities.output.is_empty()
        || model
            .capabilities
            .output
            .iter()
            .any(|item| item.starts_with("text"));
    input && output
}

fn sort_by_release(models: &mut [ModelInfo]) {
    models.sort_by(|left, right| {
        right
            .time
            .released
            .partial_cmp(&left.time.released)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
}
