// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 模型解析（对应 TS `ModelResolver`）：变体覆盖、凭据注入与运行时设置合并。

use std::collections::BTreeMap;

use protocol::credential::CredentialValue;
use protocol::model::{
    Compatibility, ModelInfo, ModelRef, ProviderActivation,
};
use serde_json::Value;

use super::{supports_text, ModelCatalog};
use crate::credential::CredentialService;
use crate::error::KernelError;
use crate::provider::{
    merge_headers, merge_overlay, model_settings, vendor_for, ProviderCatalog, Vendor,
};

/// 解析后的运行时模型：请求构造所需的一切都已展开。
#[derive(Clone, Debug)]
pub(crate) struct ResolvedModel {
    pub(crate) selected: ModelInfo,
    pub(crate) runtime: ModelInfo,
    pub(crate) settings: BTreeMap<String, Value>,
    pub(crate) headers: BTreeMap<String, String>,
    pub(crate) body: BTreeMap<String, Value>,
    pub(crate) vendor: Vendor,
    pub(crate) variant: Option<String>,
    pub(crate) api_key: Option<String>,
    pub(crate) auth_token: Option<String>,
}

impl ResolvedModel {
    pub(crate) fn api_model_id(&self) -> String {
        if self.runtime.model_id.is_empty() {
            self.runtime.id.clone()
        } else {
            self.runtime.model_id.clone()
        }
    }

    pub(crate) fn compatibility(&self) -> Option<Compatibility> {
        self.runtime.compatibility.clone()
    }
}

/// 按目录、provider 快照与当前凭据解析模型。
pub(crate) struct ModelResolver<'a> {
    catalog: &'a ModelCatalog,
    providers: &'a ProviderCatalog,
    credentials: &'a CredentialService,
}

impl<'a> ModelResolver<'a> {
    pub(crate) fn new(
        catalog: &'a ModelCatalog,
        providers: &'a ProviderCatalog,
        credentials: &'a CredentialService,
    ) -> Self {
        Self {
            catalog,
            providers,
            credentials,
        }
    }

    /// 解析指定引用或默认模型；目录中找不到时返回 `Ok(None)`。
    pub(crate) fn resolve(
        &self,
        requested: Option<ModelRef>,
    ) -> Result<Option<ResolvedModel>, KernelError> {
        match requested {
            Some(requested) => {
                let Some(selected) = self
                    .catalog
                    .get(&requested.provider, &requested.model)
                    .cloned()
                else {
                    return Ok(None);
                };
                let variant = requested.variant.clone();
                self.prepare(selected, variant.as_deref()).map(Some)
            }
            None => {
                let selected = match self.catalog.default() {
                    Some(model) if model.package.is_some() => Some(model.clone()),
                    _ => self
                        .catalog
                        .available(None)
                        .into_iter()
                        .find(|model| model.package.is_some() && supports_text(model)),
                };
                let Some(selected) = selected else {
                    return Ok(None);
                };
                let variant = self
                    .catalog
                    .requested_default()
                    .filter(|requested| {
                        requested.provider == selected.provider_id && requested.model == selected.id
                    })
                    .and_then(|requested| requested.variant.clone());
                self.prepare(selected, variant.as_deref()).map(Some)
            }
        }
    }

    /// `ModelResolver.prepare`：应用变体、读取当前凭据并合并 provider 与模型设置。
    pub(crate) fn prepare(
        &self,
        selected: ModelInfo,
        variant: Option<&str>,
    ) -> Result<ResolvedModel, KernelError> {
        let provider = self.providers.get(&selected.provider_id);
        let integration_id = provider
            .as_ref()
            .and_then(|provider| provider.integration_id.clone())
            .unwrap_or_else(|| selected.provider_id.to_string());
        let credential = self.credentials.selected_value(&integration_id)?;
        let variant = variant
            .filter(|value| *value != "default")
            .map(str::to_owned);
        let selected_variant = with_variant(selected.clone(), variant.as_deref())?;

        let provider_settings = provider
            .as_ref()
            .map(|provider| provider.overlays.settings.clone())
            .unwrap_or_default();
        let settings = merge_overlay(
            &provider_settings,
            &model_settings(&selected_variant.overlays.settings),
        );
        let package = selected_variant
            .package
            .clone()
            .or_else(|| provider.as_ref().and_then(|provider| provider.package.clone()));
        let legacy_key = self
            .providers
            .legacy_keys
            .get(&selected.provider_id)
            .cloned();

        let has_configured_auth = has_configured_auth(&settings) || legacy_key.is_some();
        let had_credential = credential.is_some();
        let (api_key, auth_token) = match credential {
            Some(CredentialValue::Key { key, .. }) => (Some(key), None),
            Some(CredentialValue::OAuth { access, .. }) => {
                token_settings(package.as_deref(), access)
            }
            Some(CredentialValue::External { .. }) => (None, None),
            None => match legacy_key {
                Some(key) => (Some(key), None),
                None => configured_auth(&settings),
            },
        };
        let provider_enabled = provider
            .as_ref()
            .is_some_and(|provider| provider.activation == ProviderActivation::Enabled);
        // TS：启用的 provider 没有凭据、也没有配置任何认证时，API key 包去掉认证，
        // 交给本地/环境认证（例如本地 Ollama 或托管网关）。
        let (api_key, auth_token) =
            if provider_enabled && !had_credential && !has_configured_auth && uses_api_key_auth(package.as_deref())
            {
                (None, None)
            } else {
                (api_key, auth_token)
            };

        let mut runtime = selected_variant;
        runtime.package = package.clone();
        runtime.overlays.settings = settings.clone();
        let headers = runtime.overlays.headers.clone();
        let body = runtime.overlays.body.clone();
        let vendor = vendor_for(package.as_deref());

        Ok(ResolvedModel {
            selected,
            runtime,
            settings,
            headers,
            body,
            vendor,
            variant,
            api_key,
            auth_token,
        })
    }
}

/// `ModelResolver.withVariant`：未知变体报错；`"default"` 等同未指定。
pub(crate) fn with_variant(
    model: ModelInfo,
    variant_id: Option<&str>,
) -> Result<ModelInfo, KernelError> {
    let id = variant_id.filter(|variant| *variant != "default");
    let variant = id.and_then(|id| {
        model
            .variants
            .iter()
            .find(|item| item.id == id)
            .cloned()
    });
    if let Some(id) = id.filter(|_| variant.is_none()) {
        return Err(KernelError::VariantUnavailable {
            provider: model.provider_id.clone(),
            model: model.id.clone(),
            variant: id.to_owned(),
        });
    }
    let Some(variant) = variant else {
        return Ok(model);
    };
    let mut variant_settings = variant.overlays.settings.clone();
    // 变体不能改变 prompt cache；配置允许未知键，这里统一丢弃。
    variant_settings.remove("cache");
    let mut merged = model;
    merged.overlays.settings = merge_overlay(
        &merged.overlays.settings,
        &model_settings(&variant_settings),
    );
    merged.overlays.headers = merge_headers(&merged.overlays.headers, &variant.overlays.headers);
    merged.overlays.body = merge_overlay(&merged.overlays.body, &variant.overlays.body);
    Ok(merged)
}

fn configured_auth(settings: &BTreeMap<String, Value>) -> (Option<String>, Option<String>) {
    let read = |key: &str| {
        settings
            .get(key)
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
    };
    let api_key = read("apiKey").or_else(|| read("accessToken"));
    let auth_token = read("authToken");
    (api_key, auth_token)
}

fn has_configured_auth(settings: &BTreeMap<String, Value>) -> bool {
    ["apiKey", "authToken", "accessToken"].into_iter().any(|key| {
        settings
            .get(key)
            .and_then(Value::as_str)
            .is_some_and(|value| !value.is_empty())
    })
}

fn token_settings(
    package: Option<&str>,
    token: String,
) -> (Option<String>, Option<String>) {
    let name = package
        .map(|value| value.strip_prefix("aisdk:").unwrap_or(value))
        .unwrap_or_default();
    if name == "@vulkara/ai/providers/anthropic"
        || name == "@vulkara/ai/providers/anthropic-compatible"
    {
        (None, Some(token))
    } else {
        (Some(token), None)
    }
}

const API_KEY_AUTH_PACKAGES: [&str; 30] = [
    "@ai-sdk/openai",
    "@ai-sdk/anthropic",
    "@ai-sdk/cerebras",
    "@ai-sdk/deepinfra",
    "@ai-sdk/openai-compatible",
    "@ai-sdk/google",
    "@ai-sdk/groq",
    "@ai-sdk/mistral",
    "@ai-sdk/togetherai",
    "@ai-sdk/xai",
    "@openrouter/ai-sdk-provider",
    "@ai-sdk/azure",
    "@vulkara/ai/providers/openai",
    "@vulkara/ai/providers/anthropic",
    "@vulkara/ai/providers/anthropic-compatible",
    "@vulkara/ai/providers/baseten",
    "@vulkara/ai/providers/cerebras",
    "@vulkara/ai/providers/cloudflare-ai-gateway",
    "@vulkara/ai/providers/cloudflare-workers-ai",
    "@vulkara/ai/providers/deepinfra",
    "@vulkara/ai/providers/deepseek",
    "@vulkara/ai/providers/fireworks",
    "@vulkara/ai/providers/openai-compatible",
    "@vulkara/ai/providers/google",
    "@vulkara/ai/providers/google/interactions",
    "@vulkara/ai/providers/groq",
    "@vulkara/ai/providers/mistral",
    "@vulkara/ai/providers/togetherai",
    "@vulkara/ai/providers/xai",
    "@vulkara/ai/providers/openrouter",
];

fn uses_api_key_auth(package: Option<&str>) -> bool {
    let Some(name) = package else {
        return false;
    };
    let name = name.strip_prefix("aisdk:").unwrap_or(name);
    API_KEY_AUTH_PACKAGES.contains(&name)
        || name.starts_with("@vulkara/ai/providers/openai/")
        || name.starts_with("@vulkara/ai/providers/azure/")
}
