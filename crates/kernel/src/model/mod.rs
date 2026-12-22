// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 模型请求契约、模型目录、解析器与重试策略。

use std::collections::BTreeMap;
use std::time::Duration;

use futures_util::StreamExt;
use protocol::message::Message;
use protocol::model::{Compatibility, TokenUsage};
use serde_json::Value;

use crate::error::{KernelError, ProviderFailure};
use crate::provider::ModelProvider;
use crate::tool::ToolDefinition;

mod catalog;
mod resolver;
mod retry;

pub(crate) use catalog::{ModelCatalog, supports_text};
pub(crate) use resolver::{ModelResolver, ResolvedModel, with_variant};
pub(crate) use retry::{OneShotPolicy, RetryDecision, RetryPolicy};

/// 传给 provider 的一次推理请求；已携带解析后的运行时配置。
#[derive(Clone, Debug)]
pub(crate) struct ModelRequest {
    /// 发给上游的供应商 API 模型 ID（可能不同于目录 ID）。
    pub(crate) api_model_id: String,
    pub(crate) system_prompt: String,
    pub(crate) messages: Vec<Message>,
    pub(crate) tools: Vec<ToolDefinition>,
    pub(crate) settings: BTreeMap<String, Value>,
    pub(crate) headers: BTreeMap<String, String>,
    pub(crate) body: BTreeMap<String, Value>,
    pub(crate) compatibility: Option<Compatibility>,
    pub(crate) api_key: Option<String>,
    pub(crate) auth_token: Option<String>,
}

impl ResolvedModel {
    /// 用解析后的运行时配置组装一次请求。
    pub(crate) fn request(
        &self,
        system_prompt: String,
        messages: Vec<Message>,
        tools: Vec<ToolDefinition>,
    ) -> ModelRequest {
        ModelRequest {
            api_model_id: self.api_model_id(),
            system_prompt,
            messages,
            tools,
            settings: self.settings.clone(),
            headers: self.headers.clone(),
            body: self.body.clone(),
            compatibility: self.compatibility(),
            api_key: self.api_key.clone(),
            auth_token: self.auth_token.clone(),
        }
    }
}

/// provider 适配器折叠后的流事件。
#[derive(Clone, Debug)]
pub(crate) enum ModelStreamEvent {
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

/// 一次性调用（标题/摘要）：收集全部文本增量，未产生输出前的可重试失败按
/// [`OneShotPolicy`] 退避重试。
pub(crate) async fn stream_text(
    provider: &dyn ModelProvider,
    request: ModelRequest,
) -> Result<String, KernelError> {
    let mut policy = OneShotPolicy::new();
    loop {
        let mut stream = provider.stream(request.clone());
        let mut text = String::new();
        let mut failure: Option<ProviderFailure> = None;
        while let Some(item) = stream.next().await {
            match item {
                Ok(ModelStreamEvent::TextDelta(delta)) => text.push_str(&delta),
                Ok(_) => {}
                Err(KernelError::Provider(error)) => {
                    failure = Some(error);
                    break;
                }
                Err(error) => return Err(error),
            }
        }
        match failure {
            None => return Ok(text),
            Some(failure) if text.is_empty() => match policy.decide(&failure) {
                Some(delay) => {
                    tokio::time::sleep(Duration::from_millis(delay)).await;
                }
                None => return Err(KernelError::Provider(failure)),
            },
            Some(failure) => return Err(KernelError::Provider(failure)),
        }
    }
}
