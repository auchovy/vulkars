// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! provider 目录构建（对应 TS `Provider` 服务与 `ConfigProviderPlugin`）。
//!
//! 输入是启动配置和合并后的 Vulkara 配置文档；输出是可用的 provider 及其模型。
//! 模型为配置覆盖后的基模型；provider 级的 canonical / settings / headers / body
//! 合并在 [`crate::model::catalog`] 里按 TS `Model.read` 语义统一应用。

use std::collections::BTreeMap;

use ai::DEFAULT_PACKAGE;
use protocol::config::{
    ConfigInfo, ModelCapabilitiesOverride, ModelConfig, ModelCostList,
    ProviderConfig as ConfiguredProvider,
};
use protocol::model::{
    ModelCapabilities, ModelCost, ModelCostCache, ModelInfo, ModelLimit, ModelStatus, ModelTime,
    ModelVariant, ProviderActivation, ProviderId, ProviderInfo, ProviderRequest,
};
use serde_json::Value;

use super::{merge_compatibility, merge_headers, merge_overlay};
use crate::config::KernelConfig;

/// 一个 provider 及其原始模型定义（尚未应用 provider 级合并）。
#[derive(Clone, Debug)]
pub(crate) struct ProviderRecord {
    pub(crate) info: ProviderInfo,
    pub(crate) models: BTreeMap<String, ModelInfo>,
}

/// 某个位置下的 provider 快照。
#[derive(Clone, Debug, Default)]
pub(crate) struct ProviderCatalog {
    pub(crate) records: BTreeMap<ProviderId, ProviderRecord>,
    pub(crate) available: Vec<ProviderId>,
    /// 启动配置里的 provider 密钥，只供运行时解析凭据使用。
    pub(crate) legacy_keys: BTreeMap<ProviderId, String>,
}

impl ProviderCatalog {
    /// 按内置预设、启动配置与配置文档构建 provider 目录。
    pub(crate) fn build(config: &KernelConfig, info: &ConfigInfo) -> Self {
        let mut records = preset_records();

        for legacy in &config.providers {
            let id = legacy.id.clone();
            let record = records.entry(id.clone()).or_insert_with(|| ProviderRecord {
                info: empty_provider(id.clone()),
                models: BTreeMap::new(),
            });
            record.info.activation = ProviderActivation::Enabled;
            record
                .info
                .overlays
                .settings
                .insert("baseURL".to_owned(), Value::String(legacy.base_url.clone()));
            if let Some(default_model) = config
                .default_model
                .as_ref()
                .filter(|model| model.provider == id)
            {
                record
                    .models
                    .entry(default_model.model.clone())
                    .or_insert_with(|| default_model_info(&id, &default_model.model));
            }
        }

        if let Some(providers) = &info.providers {
            for (id_string, item) in providers {
                let id = ProviderId::new(id_string);
                apply_configured_provider(&mut records, id, item);
            }
        }

        let available = records
            .values()
            .filter(|record| available(&record.info))
            .map(|record| record.info.id.clone())
            .collect();

        Self {
            records,
            available,
            legacy_keys: super::legacy_api_keys(config),
        }
    }

    /// `Provider.available()`：启用或自动可用的 provider。
    pub(crate) fn available(&self) -> Vec<ProviderInfo> {
        self.available
            .iter()
            .filter_map(|id| self.records.get(id))
            .map(|record| record.info.clone())
            .collect()
    }

    /// `Provider.get(id)`：记录存在即返回，包含禁用项。
    pub(crate) fn get(&self, id: &ProviderId) -> Option<ProviderInfo> {
        self.records.get(id).map(|record| record.info.clone())
    }
}

fn available(info: &ProviderInfo) -> bool {
    match info.activation {
        ProviderActivation::Disabled => false,
        ProviderActivation::Enabled => true,
        // 尚未接入 integration 连接：无显式集成绑定的 auto provider 视为可用。
        ProviderActivation::Auto => info.integration_id.is_none(),
    }
}

fn preset_records() -> BTreeMap<ProviderId, ProviderRecord> {
    let mut records = BTreeMap::new();
    for preset in ai::providers() {
        let id = ProviderId::new(preset.id);
        let mut info = empty_provider(id.clone());
        info.name = preset.name.to_owned();
        info.package = Some(preset.package.to_owned());
        info.env = preset.env.iter().map(|name| (*name).to_owned()).collect();
        info.overlays.settings = preset.settings();
        let mut models = BTreeMap::new();
        for model in preset.models {
            let mut entry = empty_model(&id, model.id);
            entry.name = model.name.to_owned();
            entry.family = model.family.map(str::to_owned);
            entry.time = ModelTime {
                released: parse_release_date(model.released).unwrap_or(0.0),
            };
            entry.cost = vec![ModelCost {
                tier: None,
                input: model.input_cost,
                output: model.output_cost,
                cache: ModelCostCache::default(),
            }];
            models.insert(model.id.to_owned(), entry);
        }
        records.insert(id, ProviderRecord { info, models });
    }
    records
}

fn empty_provider(id: ProviderId) -> ProviderInfo {
    ProviderInfo {
        name: id.to_string(),
        id,
        canonical: None,
        integration_id: None,
        activation: ProviderActivation::Auto,
        package: Some(DEFAULT_PACKAGE.to_owned()),
        env: Vec::new(),
        compatibility: None,
        overlays: ProviderRequest::default(),
    }
}

fn empty_model(provider_id: &ProviderId, model_id: &str) -> ModelInfo {
    ModelInfo {
        id: model_id.to_owned(),
        model_id: model_id.to_owned(),
        provider_id: provider_id.clone(),
        canonical: None,
        kind: None,
        family: None,
        name: model_id.to_owned(),
        compatibility: None,
        package: None,
        overlays: ProviderRequest::default(),
        capabilities: ModelCapabilities::default(),
        variants: Vec::new(),
        time: ModelTime::default(),
        cost: Vec::new(),
        status: ModelStatus::Active,
        enabled: true,
        limit: ModelLimit::default(),
    }
}

fn default_model_info(provider_id: &ProviderId, model_id: &str) -> ModelInfo {
    empty_model(provider_id, model_id)
}

fn apply_configured_provider(
    records: &mut BTreeMap<ProviderId, ProviderRecord>,
    id: ProviderId,
    item: &ConfiguredProvider,
) {
    let current = records.get(&id).cloned();
    let previous_canonical = current
        .as_ref()
        .and_then(|record| record.info.canonical.clone());
    let canonical_target = item
        .canonical
        .clone()
        .or_else(|| previous_canonical.clone());
    let source_id = canonical_target.clone().unwrap_or_else(|| id.clone());
    let changed = item.canonical.is_some() && item.canonical != previous_canonical;
    let source = records.get(&source_id).cloned();

    let mut record = match current {
        Some(record) => record,
        None => ProviderRecord {
            info: empty_provider(id.clone()),
            models: BTreeMap::new(),
        },
    };

    if changed {
        if let Some(source) = &source {
            let integration_id = record.info.integration_id.clone();
            record.info = source.info.clone();
            record.info.id = id.clone();
            record.info.integration_id = integration_id;
        }
    }

    record.info.activation = ProviderActivation::Enabled;
    if let Some(canonical) = &item.canonical {
        record.info.canonical = Some(canonical.clone());
    }
    if let Some(name) = &item.name {
        record.info.name = name.clone();
    }
    if let Some(env) = &item.env {
        record.info.env = env.clone();
    }
    if let Some(package) = &item.package {
        record.info.package = Some(package.clone());
    }
    if let Some(compatibility) = &item.compatibility {
        record.info.compatibility =
            merge_compatibility(record.info.compatibility, Some(compatibility.clone()));
    }
    if let Some(settings) = &item.settings {
        record.info.overlays.settings = merge_overlay(&record.info.overlays.settings, settings);
    }
    if let Some(headers) = &item.headers {
        record.info.overlays.headers = merge_headers(&record.info.overlays.headers, headers);
    }
    if let Some(body) = &item.body {
        record.info.overlays.body = merge_overlay(&record.info.overlays.body, body);
    }

    let provider_base_url = item
        .settings
        .as_ref()
        .and_then(|settings| settings.get("baseURL"))
        .is_some();
    if provider_base_url {
        for model in record.models.values_mut() {
            model.overlays.settings.remove("baseURL");
        }
    }

    if let Some(models) = &item.models {
        for (model_id, config) in models {
            let base = source
                .as_ref()
                .and_then(|source| {
                    source
                        .models
                        .get(config.model_id.as_deref().unwrap_or(model_id))
                        .or_else(|| source.models.get(model_id))
                })
                .cloned();
            let inherit = changed || !record.models.contains_key(model_id);
            let existing = record
                .models
                .get(model_id)
                .cloned()
                .unwrap_or_else(|| empty_model(&id, model_id));
            let mut model = if inherit {
                let mut model = base.clone().unwrap_or_else(|| empty_model(&id, model_id));
                if item.package.is_some() {
                    model.package = None;
                }
                if provider_base_url {
                    model.overlays.settings.remove("baseURL");
                }
                model
            } else {
                existing
            };
            model.id = model_id.clone();
            model.provider_id = id.clone();
            apply_model_config(&mut model, config);
            record.models.insert(model_id.clone(), model);
        }
    }

    records.insert(id, record);
}

fn apply_model_config(model: &mut ModelInfo, config: &ModelConfig) {
    if let Some(kind) = &config.kind {
        model.kind = Some(kind.clone());
    }
    if let Some(family) = &config.family {
        model.family = Some(family.clone());
    }
    if let Some(name) = &config.name {
        if !name.is_empty() {
            model.name = name.clone();
        }
    }
    if let Some(model_id) = &config.model_id {
        model.model_id = model_id.clone();
    }
    if let Some(release) = &config.release_date {
        if let Some(released) = parse_release_date(release) {
            model.time = ModelTime { released };
        }
    }
    if let Some(compatibility) = &config.compatibility {
        model.compatibility =
            merge_compatibility(model.compatibility.clone(), Some(compatibility.clone()));
    }
    if let Some(package) = &config.package {
        model.package = Some(package.clone());
    }
    if let Some(settings) = &config.settings {
        model.overlays.settings = merge_overlay(&model.overlays.settings, settings);
    }
    if let Some(headers) = &config.headers {
        model.overlays.headers = merge_headers(&model.overlays.headers, headers);
    }
    if let Some(body) = &config.body {
        model.overlays.body = merge_overlay(&model.overlays.body, body);
    }
    if let Some(capabilities) = &config.capabilities {
        model.capabilities = merge_capabilities(capabilities, &model.capabilities);
    }
    if let Some(limit) = &config.limit {
        model.limit = merge_limit(model.limit.clone(), limit.clone());
    }
    if let Some(variants) = &config.variants {
        for variant in variants {
            merge_variant(&mut model.variants, variant);
        }
    }
    if let Some(cost) = &config.cost {
        let costs: Vec<ModelCost> = match cost {
            ModelCostList::One(cost) => vec![cost.clone()],
            ModelCostList::Many(costs) => costs.clone(),
        };
        model.cost = costs
            .into_iter()
            .map(|cost| ModelCost {
                tier: cost.tier.clone(),
                input: cost.input,
                output: cost.output,
                cache: ModelCostCache {
                    read: cost.cache.read,
                    write: cost.cache.write,
                },
            })
            .collect();
    }
    if let Some(disabled) = config.disabled {
        model.enabled = !disabled;
    }
}

fn merge_capabilities(
    override_capabilities: &ModelCapabilitiesOverride,
    base: &ModelCapabilities,
) -> ModelCapabilities {
    ModelCapabilities {
        tools: override_capabilities.tools.unwrap_or(base.tools),
        input: override_capabilities
            .input
            .clone()
            .unwrap_or_else(|| base.input.clone()),
        output: override_capabilities
            .output
            .clone()
            .unwrap_or_else(|| base.output.clone()),
        temperature: override_capabilities.temperature.or(base.temperature),
    }
}

fn merge_limit(base: ModelLimit, overlay: ModelLimit) -> ModelLimit {
    ModelLimit {
        context: if overlay.context == 0 {
            base.context
        } else {
            overlay.context
        },
        input: overlay.input.or(base.input),
        output: if overlay.output == 0 {
            base.output
        } else {
            overlay.output
        },
    }
}

fn merge_variant(variants: &mut Vec<ModelVariant>, patch: &ModelVariant) {
    match variants.iter_mut().find(|variant| variant.id == patch.id) {
        Some(existing) => {
            existing.overlays.settings =
                merge_overlay(&existing.overlays.settings, &patch.overlays.settings);
            existing.overlays.headers =
                merge_headers(&existing.overlays.headers, &patch.overlays.headers);
            existing.overlays.body = merge_overlay(&existing.overlays.body, &patch.overlays.body);
        }
        None => variants.push(patch.clone()),
    }
}

/// 解析 `YYYY-MM-DD` 发布日为 UTC 零点的 Unix 毫秒；非法输入返回 `None`。
fn parse_release_date(value: &str) -> Option<f64> {
    let date = value.get(..10)?;
    let mut parts = date.split('-');
    let year: i64 = parts.next()?.parse().ok()?;
    let month: i64 = parts.next()?.parse().ok()?;
    let day: i64 = parts.next()?.parse().ok()?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let y = year - i64::from(month <= 2);
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some((days as f64) * 86_400_000.0)
}
