// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 模型 provider 目录、协议适配器与模型探测；kernel 唯一允许发起模型网络请求的位置。

use std::collections::HashMap;
use std::pin::Pin;
use std::sync::Arc;

use futures_util::Stream;
use protocol::model::ProviderId;
use std::collections::BTreeMap;

use crate::config::{KernelConfig, ProviderConfig};
use crate::error::KernelError;
use crate::model::{ModelRequest, ModelStreamEvent};

mod anthropic;
mod catalog;
mod http;
mod models;
pub(crate) mod overlays;
mod openai;
mod sse;

pub(crate) use catalog::ProviderCatalog;
pub(crate) use models::list as list_models;
pub(crate) use overlays::{
    merge_compatibility, merge_headers, merge_overlay, model_settings,
};

pub(crate) type ProviderStream<'a> =
    Pin<Box<dyn Stream<Item = Result<ModelStreamEvent, KernelError>> + Send + 'a>>;

/// 流式模型推理接口；测试用假实现替换真实网络调用。
pub(crate) trait ModelProvider: Send + Sync {
    fn stream<'a>(&'a self, request: ModelRequest) -> ProviderStream<'a>;
}

/// 协议族：按 provider package 选择请求与流解析格式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Vendor {
    OpenAi,
    Anthropic,
}

/// 去掉 `aisdk:` 前缀后，按包名判断协议族。
pub(crate) fn vendor_for(package: Option<&str>) -> Vendor {
    let name = package
        .map(|value| value.strip_prefix("aisdk:").unwrap_or(value))
        .unwrap_or_default();
    if name.contains("/anthropic") {
        Vendor::Anthropic
    } else {
        Vendor::OpenAi
    }
}

/// 按协议族构造无状态适配器；具体地址与凭据由请求携带。
pub(crate) fn adapter(vendor: Vendor) -> Arc<dyn ModelProvider> {
    match vendor {
        Vendor::OpenAi => Arc::new(openai::OpenAiProvider),
        Vendor::Anthropic => Arc::new(anthropic::AnthropicProvider),
    }
}

/// 测试与显式注入用的 provider 表；生产回合按目录解析后使用 [`adapter`]。
#[derive(Clone, Default)]
pub(crate) struct ProviderRegistry {
    providers: HashMap<ProviderId, Arc<dyn ModelProvider>>,
}

impl ProviderRegistry {

    pub(crate) fn get(&self, provider_id: &ProviderId) -> Option<Arc<dyn ModelProvider>> {
        self.providers.get(provider_id).cloned()
    }
}

/// 旧版启动配置里 provider 的密钥；只在解析运行时凭据时使用。
pub(crate) fn legacy_api_keys(config: &KernelConfig) -> BTreeMap<ProviderId, String> {
    config
        .providers
        .iter()
        .filter_map(|provider: &ProviderConfig| {
            provider
                .api_key
                .clone()
                .filter(|key| !key.is_empty())
                .map(|key| (provider.id.clone(), key))
        })
        .collect()
}
