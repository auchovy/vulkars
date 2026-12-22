// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 按 provider package 选择协议族与对应的无状态适配器。
use std::sync::Arc;

use super::ModelProvider;
use super::anthropic::AnthropicProvider;
use super::openai::OpenAiProvider;

/// 协议族：由 provider package 选择请求与流解析格式。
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

/// 按协议族构造无状态适配器；具体地址与凭据由连接配置携带。
pub(crate) fn adapter(vendor: Vendor) -> Arc<dyn ModelProvider> {
    match vendor {
        Vendor::OpenAi => Arc::new(OpenAiProvider),
        Vendor::Anthropic => Arc::new(AnthropicProvider),
    }
}
