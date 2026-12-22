// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! OpenAI 兼容自定义端点 SDK。

use protocol::message::Message;
use protocol::provider::ProviderModelsEntry;

use crate::error::ProviderFailure;
use crate::select::Vendor;
use crate::{Credential, ModelRequest, ProviderStream, ToolDefinition};

use super::client::SdkClient;

/// 绑定自定义端点的 OpenAI 兼容 SDK 客户端。
pub struct Client {
    inner: SdkClient,
}

impl Client {
    /// 以 API 密钥实例化客户端。
    pub fn new(api_key: impl Into<String>) -> Self {
        Self {
            inner: SdkClient::custom(Vendor::OpenAi)
                .with_credential(Credential::ApiKey(api_key.into())),
        }
    }

    /// 不带凭据实例化；适合本地服务或无需认证的网关。
    pub fn without_key() -> Self {
        Self {
            inner: SdkClient::custom(Vendor::OpenAi),
        }
    }

    /// 绑定自定义端点地址。
    pub fn with_endpoint(mut self, endpoint: impl Into<String>) -> Self {
        self.inner = self.inner.with_endpoint(endpoint);
        self
    }

    /// 绑定访问凭据。
    pub fn with_credential(mut self, credential: Credential) -> Self {
        self.inner = self.inner.with_credential(credential);
        self
    }

    /// 构造一次携带客户端默认生成参数的推理请求。
    pub fn request(
        &self,
        model: impl Into<String>,
        system_prompt: impl Into<String>,
        messages: Vec<Message>,
        tools: Vec<ToolDefinition>,
    ) -> ModelRequest {
        self.inner.request(model, system_prompt, messages, tools)
    }

    /// 发起流式推理。
    pub fn stream(&self, request: ModelRequest) -> ProviderStream<'_> {
        self.inner.stream(request)
    }

    /// 探测当前端点可用模型。
    pub async fn list_models(&self) -> Result<Vec<ProviderModelsEntry>, ProviderFailure> {
        self.inner.list_models().await
    }
}
