// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 模型供应商适配层：统一凭据、请求、流事件与失败协议；所有供应商 API 请求都由这里发出。

use std::pin::Pin;

use futures_util::Stream;
use protocol::message::Message;
use protocol::model::TokenUsage;
use serde::{Deserialize, Serialize};
use serde_json::Value;

mod anthropic;
mod error;
mod http;
mod models;
mod openai;
pub mod overlays;
pub mod providers;
mod select;
mod sse;

pub use error::{ProviderFailure, ProviderFailureKind};
pub(crate) use providers::Invocation;
pub use providers::{
    ModelPreset, Provider, ProviderPreset, connect, default_provider_info,
    filters_zero_cost_models, is_popular_provider, is_recommended_provider, popular_providers,
    provider, provider_description, provider_rank, providers,
};

/// 提供给模型选用的工具定义。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ToolDefinition {
    pub name: String,
    pub description: String,
    /// JSON Schema 描述工具参数。
    pub parameters: Value,
}

/// 提供商访问凭据：API 密钥、OAuth 访问令牌或外部集成凭据。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Credential {
    ApiKey(String),
    AccessToken(String),
    External,
}

/// 传给供应商适配器的一次推理请求，只包含标准输入。
#[derive(Clone, Debug)]
pub struct ModelRequest {
    /// 本次请求使用的模型 ID。
    pub model: String,
    pub system_prompt: String,
    pub messages: Vec<Message>,
    pub tools: Vec<ToolDefinition>,
    pub options: GenerationOptions,
}

/// 标准生成参数；未设置的项使用适配器默认值或省略。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GenerationOptions {
    pub max_tokens: Option<u64>,
    pub temperature: Option<f64>,
    pub top_p: Option<f64>,
    pub reasoning_effort: Option<String>,
}

/// 所有供应商适配器统一折叠后的流事件。
#[derive(Clone, Debug)]
pub enum ModelStreamEvent {
    TextDelta(String),
    ReasoningDelta(String),
    /// 工具输入开始生成：适配器拿到调用 id 与工具名时发出一次。
    ToolInputStarted {
        id: String,
        name: String,
    },
    /// 工具参数文本的增量片段；没有增量能力的适配器可以不发。
    ToolInputDelta {
        id: String,
        delta: String,
    },
    ToolCall {
        id: String,
        name: String,
        arguments: Value,
    },
    Finished {
        usage: Option<TokenUsage>,
    },
}

/// 适配器流：统一事件与供应商失败。
pub type ProviderStream<'a> =
    Pin<Box<dyn Stream<Item = Result<ModelStreamEvent, ProviderFailure>> + Send + 'a>>;

/// 流式模型推理接口；所有供应商适配器都实现这一契约。
pub(crate) trait ModelProvider: Send + Sync {
    fn stream<'a>(&'a self, invocation: Invocation) -> ProviderStream<'a>;
}
