// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 供应商连接配置：统一解析目录、凭据与请求覆盖，对外只保留标准语义。

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use protocol::model::{Compatibility, ModelInfo, ProviderActivation, ProviderInfo};
use serde_json::Value;

use crate::error::ProviderFailure;
use crate::overlays::{
    DEFAULT_CHUNK_TIMEOUT_MS, DEFAULT_HEADER_TIMEOUT_MS, duration_ms, merge_compatibility,
    merge_headers, merge_overlay, model_settings,
};
use crate::select::{Vendor, vendor_for};
use crate::{Credential, GenerationOptions, ModelRequest};

use super::{ProviderPreset, provider_for_package, token_settings, uses_api_key_auth};

/// 一次推理调用的内部上下文：标准请求加上客户端绑定的连接配置。
pub(crate) struct Invocation {
    pub(crate) connection: Arc<Connection>,
    pub(crate) request: ModelRequest,
}

/// 客户端绑定的连接配置；协议族、端点、凭据与请求覆盖都留在这里。
#[derive(Clone)]
pub(crate) struct Connection {
    pub(crate) vendor: Vendor,
    pub(crate) preset: Option<&'static ProviderPreset>,
    pub(crate) endpoint: Option<String>,
    pub(crate) api_key: Option<String>,
    pub(crate) auth_token: Option<String>,
    pub(crate) headers: BTreeMap<String, String>,
    pub(crate) body: BTreeMap<String, Value>,
    pub(crate) compatibility: Option<Compatibility>,
    pub(crate) settings: BTreeMap<String, Value>,
}

impl Connection {
    /// 按内置预设构造默认连接。
    pub(crate) fn from_preset(preset: &'static ProviderPreset) -> Self {
        Self {
            vendor: preset.vendor(),
            preset: Some(preset),
            endpoint: Some(preset.base_url.to_owned()),
            api_key: None,
            auth_token: None,
            headers: BTreeMap::new(),
            body: BTreeMap::new(),
            compatibility: None,
            settings: preset.settings(),
        }
    }

    /// 构造没有默认端点的自定义协议族连接。
    pub(crate) fn custom(vendor: Vendor) -> Self {
        Self {
            vendor,
            preset: None,
            endpoint: None,
            api_key: None,
            auth_token: None,
            headers: BTreeMap::new(),
            body: BTreeMap::new(),
            compatibility: None,
            settings: BTreeMap::new(),
        }
    }

    /// 从 provider 与模型配置解析连接：合并覆盖、选择协议族并归一化凭据。
    pub(crate) fn resolve(
        provider: Option<&ProviderInfo>,
        model: &ModelInfo,
        credential: Option<Credential>,
    ) -> Self {
        let package = model
            .package
            .clone()
            .or_else(|| provider.and_then(|provider| provider.package.clone()));
        let preset = package.as_deref().and_then(provider_for_package);

        let provider_settings = provider
            .map(|provider| provider.overlays.settings.clone())
            .unwrap_or_default();
        let settings = merge_overlay(
            &provider_settings,
            &model_settings(&model.overlays.settings),
        );
        let provider_headers = provider
            .map(|provider| provider.overlays.headers.clone())
            .unwrap_or_default();
        let headers = merge_headers(&provider_headers, &model.overlays.headers);
        let provider_body = provider
            .map(|provider| provider.overlays.body.clone())
            .unwrap_or_default();
        let body = merge_overlay(&provider_body, &model.overlays.body);
        let compatibility = merge_compatibility(
            provider.and_then(|provider| provider.compatibility.clone()),
            model.compatibility.clone(),
        );

        let had_credential = credential.is_some();
        let (api_key, auth_token) = match credential {
            Some(Credential::ApiKey(key)) => (Some(key), None),
            Some(Credential::AccessToken(access)) => token_settings(package.as_deref(), access),
            Some(Credential::External) => (None, None),
            None => configured_auth(&settings),
        };
        let has_configured_auth = has_configured_auth(&settings);
        let provider_enabled =
            provider.is_some_and(|provider| provider.activation == ProviderActivation::Enabled);
        let (api_key, auth_token) = if provider_enabled
            && !had_credential
            && !has_configured_auth
            && uses_api_key_auth(package.as_deref())
        {
            (None, None)
        } else {
            (api_key, auth_token)
        };

        let endpoint = settings
            .get("baseURL")
            .and_then(Value::as_str)
            .filter(|base| !base.is_empty())
            .map(str::to_owned)
            .or_else(|| preset.map(|preset| preset.base_url.to_owned()));

        Self {
            vendor: vendor_for(package.as_deref()),
            preset,
            endpoint,
            api_key,
            auth_token,
            headers,
            body,
            compatibility,
            settings,
        }
    }

    pub(crate) fn set_endpoint(&mut self, endpoint: impl Into<String>) {
        self.endpoint = Some(endpoint.into());
    }

    pub(crate) fn set_credential(&mut self, credential: Credential) {
        match credential {
            Credential::ApiKey(key) => {
                self.api_key = Some(key);
                self.auth_token = None;
            }
            Credential::AccessToken(token) => {
                self.api_key = None;
                self.auth_token = None;
                if self.vendor == Vendor::Anthropic {
                    self.auth_token = Some(token);
                } else {
                    self.api_key = Some(token);
                }
            }
            Credential::External => {
                self.api_key = None;
                self.auth_token = None;
            }
        }
    }

    /// 适配器请求使用的接口根地址。
    pub(crate) fn endpoint(&self) -> Result<&str, ProviderFailure> {
        self.endpoint
            .as_deref()
            .filter(|base| !base.is_empty())
            .ok_or_else(|| ProviderFailure::protocol("provider endpoint is not configured"))
    }

    /// 模型列表探测地址：预设默认端点优先使用预设地址，自定义端点走 `/models`。
    pub(crate) fn models_endpoint(&self) -> Option<String> {
        let endpoint = self.endpoint.as_deref().filter(|base| !base.is_empty())?;
        Some(match self.preset {
            Some(preset) if endpoint == preset.base_url => preset.models_endpoint(),
            _ => format!("{}/models", endpoint.trim_end_matches('/')),
        })
    }

    /// 响应头、流分块与整体请求的超时配置。
    pub(crate) fn timeouts(&self) -> (Duration, Duration, Option<Duration>) {
        let header = Duration::from_millis(
            duration_ms(&self.settings, "headerTimeout").unwrap_or(DEFAULT_HEADER_TIMEOUT_MS),
        );
        let chunk = Duration::from_millis(
            duration_ms(&self.settings, "chunkTimeout").unwrap_or(DEFAULT_CHUNK_TIMEOUT_MS),
        );
        let total = duration_ms(&self.settings, "timeout").map(Duration::from_millis);
        (header, chunk, total)
    }

    /// 从客户端设置提取标准生成参数。
    pub(crate) fn generation_options(&self) -> GenerationOptions {
        let settings = &self.settings;
        GenerationOptions {
            max_tokens: settings
                .get("maxTokens")
                .or_else(|| settings.get("maxOutputTokens"))
                .and_then(Value::as_u64),
            temperature: settings.get("temperature").and_then(Value::as_f64),
            top_p: settings.get("topP").and_then(Value::as_f64),
            reasoning_effort: settings
                .get("reasoningEffort")
                .and_then(Value::as_str)
                .map(str::to_owned),
        }
    }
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
    ["apiKey", "authToken", "accessToken"]
        .into_iter()
        .any(|key| {
            settings
                .get(key)
                .and_then(Value::as_str)
                .is_some_and(|value| !value.is_empty())
        })
}
