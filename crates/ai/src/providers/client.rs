// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 供应商 SDK 客户端：绑定连接配置，直接发起推理与模型探测。

use std::sync::Arc;

use protocol::message::Message;
use protocol::model::{ModelInfo, ProviderInfo};
use protocol::provider::ProviderModelsEntry;

use crate::error::ProviderFailure;
use crate::models;
use crate::select::{Vendor, adapter};
use crate::{Credential, ModelProvider, ModelRequest, ProviderStream, ToolDefinition};

use super::{Connection, Invocation, ProviderPreset};

/// 运行时解析后的动态提供商客户端；自定义端点与内置预设共用同一入口。
#[derive(Clone)]
pub struct Provider {
    adapter: Arc<dyn ModelProvider>,
    connection: Arc<Connection>,
}

impl std::fmt::Debug for Provider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Provider").finish_non_exhaustive()
    }
}

impl Provider {
    pub(crate) fn from_connection(connection: Connection) -> Self {
        let adapter = adapter(connection.vendor);
        Self {
            adapter,
            connection: Arc::new(connection),
        }
    }

    pub(crate) fn from_preset(preset: &'static ProviderPreset) -> Self {
        Self::from_connection(Connection::from_preset(preset))
    }

    /// 按提供商与模型配置解析客户端，统一处理端点、凭据与请求覆盖。
    pub fn resolve(
        provider: Option<&ProviderInfo>,
        model: &ModelInfo,
        credential: Option<Credential>,
    ) -> Self {
        Self::from_connection(Connection::resolve(provider, model, credential))
    }

    pub(crate) fn with_api_key(self, api_key: impl Into<String>) -> Self {
        self.update_connection(|connection| {
            connection.api_key = Some(api_key.into());
        })
    }

    fn update_connection(mut self, update: impl FnOnce(&mut Connection)) -> Self {
        let connection = Arc::make_mut(&mut self.connection);
        update(connection);
        self
    }

    /// 构造一次携带客户端默认生成参数的统一推理请求。
    pub fn request(
        &self,
        model: impl Into<String>,
        system_prompt: impl Into<String>,
        messages: Vec<Message>,
        tools: Vec<ToolDefinition>,
    ) -> ModelRequest {
        ModelRequest {
            model: model.into(),
            system_prompt: system_prompt.into(),
            messages,
            tools,
            options: self.connection.generation_options(),
        }
    }

    /// 发起流式推理。
    pub fn stream(&self, request: ModelRequest) -> ProviderStream<'_> {
        let invocation = Invocation {
            connection: Arc::clone(&self.connection),
            request,
        };
        self.adapter.stream(invocation)
    }

    /// 探测当前提供商可用模型。
    pub async fn list_models(&self) -> Result<Vec<ProviderModelsEntry>, ProviderFailure> {
        let Some(url) = self.connection.models_endpoint() else {
            return Err(ProviderFailure::protocol(
                "provider endpoint is not configured",
            ));
        };
        models::list_at(
            &url,
            self.connection.vendor,
            self.connection.api_key.as_deref(),
            self.connection.auth_token.as_deref(),
        )
        .await
    }
}

/// 各内置提供商 SDK 客户端的内部实现。
pub(crate) struct SdkClient {
    provider: Provider,
}

impl SdkClient {
    pub(crate) fn new(preset: &'static ProviderPreset, api_key: impl Into<String>) -> Self {
        Self {
            provider: Provider::from_preset(preset).with_api_key(api_key),
        }
    }

    pub(crate) fn from_env(preset: &'static ProviderPreset) -> Option<Self> {
        preset
            .env_names()
            .iter()
            .filter_map(|name| std::env::var(name).ok())
            .find(|value| !value.is_empty())
            .map(|value| Self::new(preset, value))
    }

    pub(crate) fn without_key(preset: &'static ProviderPreset) -> Self {
        Self {
            provider: Provider::from_preset(preset),
        }
    }

    pub(crate) fn custom(vendor: Vendor) -> Self {
        Self {
            provider: Provider::from_connection(Connection::custom(vendor)),
        }
    }

    pub(crate) fn with_endpoint(mut self, endpoint: impl Into<String>) -> Self {
        self.provider = self
            .provider
            .update_connection(|connection| connection.set_endpoint(endpoint));
        self
    }

    pub(crate) fn with_credential(mut self, credential: Credential) -> Self {
        self.provider = self
            .provider
            .update_connection(|connection| connection.set_credential(credential));
        self
    }

    pub(crate) fn request(
        &self,
        model: impl Into<String>,
        system_prompt: impl Into<String>,
        messages: Vec<Message>,
        tools: Vec<ToolDefinition>,
    ) -> ModelRequest {
        self.provider.request(model, system_prompt, messages, tools)
    }

    pub(crate) fn stream(&self, request: ModelRequest) -> ProviderStream<'_> {
        self.provider.stream(request)
    }

    pub(crate) async fn list_models(&self) -> Result<Vec<ProviderModelsEntry>, ProviderFailure> {
        self.provider.list_models().await
    }
}
