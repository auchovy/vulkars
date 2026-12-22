// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 模型解析（对应 TS `ModelResolver`）：变体覆盖、凭据注入与连接配置解析。

use protocol::credential::CredentialValue;
use protocol::model::{ModelInfo, ModelRef};

use super::{ModelCatalog, supports_text};
use crate::credential::CredentialService;
use crate::error::KernelError;
use crate::provider::ProviderCatalog;
use crate::provider::overlays::{merge_headers, merge_overlay, model_settings};

/// 解析后的运行时模型：请求构造所需的标准输入与已解析的提供商客户端。
#[derive(Clone, Debug)]
pub(crate) struct ResolvedModel {
    pub(crate) selected: ModelInfo,
    pub(crate) client: ai::Provider,
    pub(crate) variant: Option<String>,
}

impl ResolvedModel {
    pub(crate) fn api_model_id(&self) -> String {
        if self.selected.model_id.is_empty() {
            self.selected.id.clone()
        } else {
            self.selected.model_id.clone()
        }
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

    /// `ModelResolver.prepare`：应用变体、读取当前凭据并把连接配置交给 `ai`。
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
        let credential = match credential {
            Some(CredentialValue::Key { key, .. }) => Some(ai::Credential::ApiKey(key)),
            Some(CredentialValue::OAuth { access, .. }) => {
                Some(ai::Credential::AccessToken(access))
            }
            Some(CredentialValue::External { .. }) => Some(ai::Credential::External),
            None => self
                .providers
                .legacy_keys
                .get(&selected.provider_id)
                .cloned()
                .map(ai::Credential::ApiKey),
        };
        let client = ai::Provider::resolve(provider.as_ref(), &selected_variant, credential);
        Ok(ResolvedModel {
            selected,
            client,
            variant,
        })
    }
}

/// `ModelResolver.withVariant`：未知变体报错；`"default"` 等同未指定。
pub(crate) fn with_variant(
    model: ModelInfo,
    variant_id: Option<&str>,
) -> Result<ModelInfo, KernelError> {
    let id = variant_id.filter(|variant| *variant != "default");
    let variant = id.and_then(|id| model.variants.iter().find(|item| item.id == id).cloned());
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
