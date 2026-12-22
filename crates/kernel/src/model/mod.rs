// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 模型请求契约、模型目录、解析器与重试策略。

use std::time::Duration;

use futures_util::StreamExt;
use protocol::message::Message;

use crate::error::{KernelError, ProviderFailure};
use crate::tool::ToolDefinition;

mod catalog;
mod resolver;
mod retry;

pub(crate) use ai::{ModelRequest, ModelStreamEvent};
pub(crate) use catalog::{ModelCatalog, supports_text};
pub(crate) use resolver::{ModelResolver, ResolvedModel, with_variant};
pub(crate) use retry::{OneShotPolicy, RetryDecision, RetryPolicy};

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

    /// 用解析后的提供商客户端发起流式推理。
    pub(crate) fn stream(&self, request: ModelRequest) -> ai::ProviderStream<'_> {
        self.client.stream(request)
    }
}

/// 一次性调用（标题/摘要）：收集全部文本增量，未产生输出前的可重试失败按
/// [`OneShotPolicy`] 退避重试。
pub(crate) async fn stream_text(
    resolved: &ResolvedModel,
    request: ModelRequest,
) -> Result<String, KernelError> {
    let mut policy = OneShotPolicy::new();
    loop {
        let mut stream = resolved.stream(request.clone());
        let mut text = String::new();
        let mut failure: Option<ProviderFailure> = None;
        while let Some(item) = stream.next().await {
            match item {
                Ok(ModelStreamEvent::TextDelta(delta)) => text.push_str(&delta),
                Ok(_) => {}
                Err(error) => {
                    failure = Some(error);
                    break;
                }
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
