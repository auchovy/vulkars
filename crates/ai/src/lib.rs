// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 模型供应商适配层：统一请求与流事件格式，所有供应商 API 请求都由这里发出。

use std::collections::BTreeMap;
use std::pin::Pin;

use futures_util::Stream;
use protocol::message::Message;
use protocol::model::{Compatibility, TokenUsage};
use serde::{Deserialize, Serialize};
use serde_json::Value;

mod anthropic;
mod error;
mod http;
mod models;
mod openai;
mod overlays;
pub mod providers;
mod select;
mod sse;

pub use error::{ProviderFailure, ProviderFailureKind, ProviderModelsError};
pub use models::list_models;
pub use overlays::{merge_compatibility, merge_headers, merge_json, merge_overlay, model_settings};
pub use providers::{
    DEFAULT_PACKAGE, ModelPreset, Provider, ProviderPreset, connect, is_popular_provider,
    is_recommended_provider, popular_providers, provider, provider_description,
    provider_for_package, provider_rank, providers, token_settings, uses_api_key_auth,
};
pub use select::{Vendor, adapter, vendor_for};

/// 提供给模型选用的工具定义。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ToolDefinition {
    pub name: String,
    pub description: String,
    /// JSON Schema 描述工具参数。
    pub parameters: Value,
}

/// 传给供应商适配器的一次推理请求；已携带解析后的运行时配置。
#[derive(Clone, Debug)]
pub struct ModelRequest {
    /// 发给上游的供应商 API 模型 ID（可能不同于目录 ID）。
    pub api_model_id: String,
    pub system_prompt: String,
    pub messages: Vec<Message>,
    pub tools: Vec<ToolDefinition>,
    pub settings: BTreeMap<String, Value>,
    pub headers: BTreeMap<String, String>,
    pub body: BTreeMap<String, Value>,
    pub compatibility: Option<Compatibility>,
    pub api_key: Option<String>,
    pub auth_token: Option<String>,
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
pub trait ModelProvider: Send + Sync {
    fn stream<'a>(&'a self, request: ModelRequest) -> ProviderStream<'a>;
}
