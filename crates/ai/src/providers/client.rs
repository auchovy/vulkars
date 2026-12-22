// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 供应商 SDK 客户端：绑定协议族、默认端点与 API 密钥，直接发起推理与模型探测。

use std::collections::BTreeMap;
use std::marker::PhantomData;
use std::sync::Arc;

use protocol::message::Message;
use protocol::provider::ProviderModelsEntry;
use serde_json::Value;

use crate::error::ProviderModelsError;
use crate::models;
use crate::select::{Vendor, adapter, vendor_for};
use crate::{ModelProvider, ModelRequest, ProviderStream, ToolDefinition};

use super::{ProviderPreset, provider_for_package};

/// 一类内置提供商的协议标记，供泛型 SDK 客户端取得自身的预设。
pub trait ProviderSpec {
    const PRESET: &'static ProviderPreset;
}

/// 绑定 API 密钥的内置提供商 SDK 客户端。
#[derive(Clone)]
pub struct Client<S: ProviderSpec> {
    provider: Provider,
    _marker: PhantomData<S>,
}

impl<S: ProviderSpec> Client<S> {
    /// 以 API 密钥实例化客户端，默认端点取自预设。
    pub fn new(api_key: impl Into<String>) -> Self {
        Self::from_provider(Provider::from_preset(S::PRESET).with_api_key(api_key))
    }

    /// 不带密钥实例化，交给环境变量或外部认证补齐。
    pub fn without_key() -> Self {
        Self::from_provider(Provider::from_preset(S::PRESET))
    }

    fn from_provider(provider: Provider) -> Self {
        Self {
            provider,
            _marker: PhantomData,
        }
    }

    /// 覆盖默认端点（例如代理或自建网关）。
    pub fn with_base_url(mut self, base_url: impl Into<String>) -> Self {
        self.provider = self.provider.with_base_url(base_url);
        self
    }

    /// 绑定 OAuth 访问令牌。
    pub fn with_auth_token(mut self, token: impl Into<String>) -> Self {
        self.provider = self.provider.with_auth_token(token);
        self
    }

    /// 构造一次携带默认端点与凭据的推理请求。
    pub fn request(
        &self,
        model: impl Into<String>,
        system_prompt: impl Into<String>,
        messages: Vec<Message>,
        tools: Vec<ToolDefinition>,
    ) -> ModelRequest {
        self.provider.request(model, system_prompt, messages, tools)
    }

    /// 发起流式推理；调用方未填端点或凭据时自动补齐。
    pub fn stream(&self, request: ModelRequest) -> ProviderStream<'_> {
        self.provider.stream(request)
    }

    /// 探测当前提供商可用模型。
    pub async fn list_models(&self) -> Result<Vec<ProviderModelsEntry>, ProviderModelsError> {
        self.provider.list_models().await
    }

    /// 该客户端的预设描述。
    pub fn preset(&self) -> &'static ProviderPreset {
        S::PRESET
    }
}

/// 运行时解析后的动态提供商客户端；自定义包与内置预设共用同一入口。
#[derive(Clone)]
pub struct Provider {
    vendor: Vendor,
    adapter: Arc<dyn ModelProvider>,
    preset: Option<&'static ProviderPreset>,
    base_url: Option<String>,
    api_key: Option<String>,
    auth_token: Option<String>,
}

impl std::fmt::Debug for Provider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Provider")
            .field("vendor", &self.vendor)
            .field("preset", &self.preset.map(|preset| preset.id))
            .field("base_url", &self.base_url)
            .finish_non_exhaustive()
    }
}

impl Provider {
    /// 按内置预设构造无凭据客户端。
    pub(crate) fn from_preset(preset: &'static ProviderPreset) -> Self {
        let vendor = preset.vendor();
        Self {
            vendor,
            adapter: adapter(vendor),
            preset: Some(preset),
            base_url: Some(preset.base_url.to_owned()),
            api_key: None,
            auth_token: None,
        }
    }

    /// 按 provider 包名、端点与凭据构造运行时客户端。
    pub fn from_package(
        package: Option<&str>,
        base_url: Option<&str>,
        api_key: Option<String>,
        auth_token: Option<String>,
    ) -> Self {
        let preset = package.and_then(provider_for_package);
        let base_url = base_url
            .filter(|url| !url.is_empty())
            .map(str::to_owned)
            .or_else(|| preset.map(|preset| preset.base_url.to_owned()));
        let vendor = vendor_for(package);
        Self {
            vendor,
            adapter: adapter(vendor),
            preset,
            base_url,
            api_key,
            auth_token,
        }
    }

    pub fn with_api_key(mut self, api_key: impl Into<String>) -> Self {
        self.api_key = Some(api_key.into());
        self
    }

    pub fn with_base_url(mut self, base_url: impl Into<String>) -> Self {
        self.base_url = Some(base_url.into());
        self
    }

    pub fn with_auth_token(mut self, token: impl Into<String>) -> Self {
        self.auth_token = Some(token.into());
        self
    }

    pub fn preset(&self) -> Option<&'static ProviderPreset> {
        self.preset
    }

    pub fn base_url(&self) -> Option<&str> {
        self.base_url.as_deref()
    }

    /// 构造一次携带默认端点与凭据的统一请求。
    pub fn request(
        &self,
        model: impl Into<String>,
        system_prompt: impl Into<String>,
        messages: Vec<Message>,
        tools: Vec<ToolDefinition>,
    ) -> ModelRequest {
        let mut settings = BTreeMap::new();
        if let Some(base_url) = &self.base_url {
            settings.insert("baseURL".to_owned(), Value::String(base_url.clone()));
        }
        ModelRequest {
            api_model_id: model.into(),
            system_prompt: system_prompt.into(),
            messages,
            tools,
            settings,
            headers: BTreeMap::new(),
            body: BTreeMap::new(),
            compatibility: None,
            api_key: self.api_key.clone(),
            auth_token: self.auth_token.clone(),
        }
    }

    /// 调用方未给地址或凭据时用接入配置补齐，再发起流式推理。
    pub fn stream(&self, mut request: ModelRequest) -> ProviderStream<'_> {
        let has_url = request
            .settings
            .get("baseURL")
            .and_then(Value::as_str)
            .is_some_and(|base| !base.is_empty());
        if !has_url {
            if let Some(base_url) = &self.base_url {
                request
                    .settings
                    .insert("baseURL".to_owned(), Value::String(base_url.clone()));
            }
        }
        if request.api_key.is_none() {
            request.api_key = self.api_key.clone();
        }
        if request.auth_token.is_none() {
            request.auth_token = self.auth_token.clone();
        }
        self.adapter.stream(request)
    }

    /// 探测当前提供商可用模型；预设模型地址优先，自定义端点走 `/models`。
    pub async fn list_models(&self) -> Result<Vec<ProviderModelsEntry>, ProviderModelsError> {
        let Some(base_url) = self.base_url.as_deref() else {
            return Err(ProviderModelsError {
                message: "provider address is not configured".to_owned(),
                kind: "provider.models.address".to_owned(),
            });
        };
        let endpoint = match self.preset {
            Some(preset) if base_url == preset.base_url => preset.models_endpoint(),
            _ => format!("{}/models", base_url.trim_end_matches('/')),
        };
        models::list_at(&endpoint, self.api_key.as_deref(), self.vendor).await
    }
}
