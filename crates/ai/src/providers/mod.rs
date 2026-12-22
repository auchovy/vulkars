// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 内置提供商目录：每家厂商一个独立模块，暴露可按 API 密钥实例化的 SDK 客户端。
//!
//! 调用方直接使用 [`anthropic::Client`]、[`openai::Client`] 等具体提供商客户端，
//! 或通过 [`providers`] / [`provider`] / [`connect`] 按 id 查询预设与动态客户端。

use std::collections::BTreeMap;

use serde_json::Value;

use crate::select::Vendor;

/// 在一个提供商模块内定义预设、协议标记与 SDK 客户端别名。
macro_rules! define_provider {
    (
        marker: $marker:ident,
        id: $id:literal,
        name: $name:literal,
        description: $description:literal,
        base_url: $base_url:literal,
        models_url: $models_url:expr,
        env: $env:expr,
        models: $models:expr,
        popular: $popular:expr,
        recommended: $recommended:expr $(,)?
    ) => {
        /// 内置提供商预设。
        pub const PRESET: $crate::providers::ProviderPreset = $crate::providers::ProviderPreset {
            id: $id,
            name: $name,
            description: $description,
            package: concat!("@vulkara/ai/providers/", $id),
            base_url: $base_url,
            models_url: $models_url,
            env: $env,
            models: $models,
            popular: $popular,
            recommended: $recommended,
        };

        /// 该提供商的协议标记。
        pub struct $marker;

        impl $crate::providers::client::ProviderSpec for $marker {
            const PRESET: &'static $crate::providers::ProviderPreset = &PRESET;
        }

        /// 用 API 密钥初始化的该提供商 SDK 客户端。
        pub type Client = $crate::providers::client::Client<$marker>;
    };
}

mod client;

pub use client::{Client as SdkClient, Provider, ProviderSpec};

pub mod alibaba;
pub mod alibaba_cn;
pub mod anthropic;
pub mod deepseek;
pub mod github_copilot;
pub mod google;
pub mod groq;
pub mod mistral;
pub mod moonshotai;
pub mod moonshotai_cn;
pub mod openai;
pub mod opencode_go;
pub mod openrouter;
pub mod vercel;
pub mod xai;
pub mod zhipuai;

/// 未声明 package 的自定义提供商使用的默认包（OpenAI 兼容协议）。
pub const DEFAULT_PACKAGE: &str = "@vulkara/ai/providers/openai-compatible";

/// 内置提供商预设里的常用模型。
#[derive(Clone, Copy, Debug)]
pub struct ModelPreset {
    pub id: &'static str,
    pub name: &'static str,
    pub family: Option<&'static str>,
    /// 发布日（`YYYY-MM-DD`），用于模型排序与「最近发布」标记。
    pub released: &'static str,
    /// 输入价格（美元 / 百万 token）；`0.0` 表示免费或未知。
    pub input_cost: f64,
    /// 输出价格（美元 / 百万 token）；`0.0` 表示免费或未知。
    pub output_cost: f64,
}

/// 构造一条预设模型记录。
pub const fn model(
    id: &'static str,
    name: &'static str,
    family: Option<&'static str>,
    released: &'static str,
    input_cost: f64,
    output_cost: f64,
) -> ModelPreset {
    ModelPreset {
        id,
        name,
        family,
        released,
        input_cost,
        output_cost,
    }
}

/// 一家内置提供商的接入描述。
#[derive(Clone, Copy, Debug)]
pub struct ProviderPreset {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    /// 协议包名；协议族由它推导，见 [`ProviderPreset::vendor`]。
    pub package: &'static str,
    pub base_url: &'static str,
    /// 模型列表探测地址；为 `None` 时使用 `{base_url}/models`。
    pub models_url: Option<&'static str>,
    pub env: &'static [&'static str],
    pub models: &'static [ModelPreset],
    /// 是否在设置页置顶展示。
    pub popular: bool,
    /// 是否在置顶区标记推荐。
    pub recommended: bool,
}

impl ProviderPreset {
    /// 该预设使用的协议族，由 package 推导以保证单一来源。
    pub fn vendor(&self) -> Vendor {
        crate::select::vendor_for(Some(self.package))
    }

    /// 默认请求设置（携带 `baseURL`）。
    pub fn settings(&self) -> BTreeMap<String, Value> {
        let mut settings = BTreeMap::new();
        settings.insert(
            "baseURL".to_owned(),
            Value::String(self.base_url.to_owned()),
        );
        settings
    }

    /// 模型列表探测地址。
    pub fn models_endpoint(&self) -> String {
        match self.models_url {
            Some(url) => url.to_owned(),
            None => format!("{}/models", self.base_url.trim_end_matches('/')),
        }
    }
}

/// 内置提供商预设表；顺序即设置页展示顺序。
const PRESETS: &[ProviderPreset] = &[
    opencode_go::PRESET,
    anthropic::PRESET,
    openai::PRESET,
    google::PRESET,
    deepseek::PRESET,
    github_copilot::PRESET,
    zhipuai::PRESET,
    alibaba::PRESET,
    alibaba_cn::PRESET,
    moonshotai::PRESET,
    moonshotai_cn::PRESET,
    openrouter::PRESET,
    vercel::PRESET,
    xai::PRESET,
    groq::PRESET,
    mistral::PRESET,
];

/// 全部内置提供商预设，按推荐顺序排列。
pub fn providers() -> &'static [ProviderPreset] {
    PRESETS
}

/// 按 id 查找内置提供商预设。
pub fn provider(id: &str) -> Option<&'static ProviderPreset> {
    PRESETS.iter().find(|preset| preset.id == id)
}

/// 按协议包名查找内置提供商预设（兼容旧版 `aisdk:` 前缀）。
pub fn provider_for_package(package: &str) -> Option<&'static ProviderPreset> {
    let name = package.strip_prefix("aisdk:").unwrap_or(package);
    PRESETS.iter().find(|preset| preset.package == name)
}

/// 设置页置顶展示的提供商，顺序即推荐顺序。
pub fn popular_providers() -> impl Iterator<Item = &'static ProviderPreset> {
    PRESETS.iter().filter(|preset| preset.popular)
}

/// 提供商是否在设置页置顶展示。
pub fn is_popular_provider(id: &str) -> bool {
    provider(id).is_some_and(|preset| preset.popular)
}

/// 置顶提供商按顺序排前，其余提供商并列排在最后。
pub fn provider_rank(id: &str) -> usize {
    popular_providers()
        .position(|preset| preset.id == id)
        .unwrap_or(usize::MAX)
}

/// 该提供商的零成本模型是否不可用（OpenCode Go 不提供免费档）。
pub fn filters_zero_cost_models(id: &str) -> bool {
    id == "opencode-go"
}

/// 设置页展示的提供商说明；含不由 SDK 预设接入的托管提供商。
pub fn provider_description(id: &str) -> Option<&'static str> {
    if let Some(preset) = provider(id) {
        return Some(preset.description);
    }
    if id.starts_with("github-copilot") {
        return Some(github_copilot::PRESET.description);
    }
    match id {
        "opencode" => Some("精选模型，包括 Claude、GPT、Gemini 等"),
        "claude-agent" => Some("使用你的 Claude 方案或其他 Claude Code 登录方式"),
        _ => None,
    }
}

/// 是否在置顶区标记推荐。
pub fn is_recommended_provider(id: &str) -> bool {
    id == "opencode" || provider(id).is_some_and(|preset| preset.recommended)
}

/// 按内置提供商 id 接入并绑定 API key；未知 id 返回 `None`。
pub fn connect(id: &str, api_key: impl Into<String>) -> Option<Provider> {
    provider(id).map(|preset| Provider::from_preset(preset).with_api_key(api_key))
}

/// package 是否使用 API key 认证（内置预设包名或旧版 AI SDK 包名）。
pub fn uses_api_key_auth(package: Option<&str>) -> bool {
    let Some(name) = package else {
        return false;
    };
    let name = name.strip_prefix("aisdk:").unwrap_or(name);
    if PRESETS.iter().any(|preset| preset.package == name) {
        return true;
    }
    LEGACY_API_KEY_PACKAGES.contains(&name)
        || name.starts_with("@vulkara/ai/providers/openai/")
        || name.starts_with("@vulkara/ai/providers/azure/")
}

/// OAuth 访问令牌按包名落到 `auth_token` 还是 `api_key`。
pub fn token_settings(package: Option<&str>, token: String) -> (Option<String>, Option<String>) {
    let name = package
        .map(|value| value.strip_prefix("aisdk:").unwrap_or(value))
        .unwrap_or_default();
    if name == "@vulkara/ai/providers/anthropic"
        || name == "@vulkara/ai/providers/anthropic-compatible"
    {
        (None, Some(token))
    } else {
        (Some(token), None)
    }
}

/// 旧版 AI SDK 与 Vulkara 包名里使用 API key 认证的白名单。
const LEGACY_API_KEY_PACKAGES: [&str; 30] = [
    "@ai-sdk/openai",
    "@ai-sdk/anthropic",
    "@ai-sdk/cerebras",
    "@ai-sdk/deepinfra",
    "@ai-sdk/openai-compatible",
    "@ai-sdk/google",
    "@ai-sdk/groq",
    "@ai-sdk/mistral",
    "@ai-sdk/togetherai",
    "@ai-sdk/xai",
    "@openrouter/ai-sdk-provider",
    "@ai-sdk/azure",
    "@vulkara/ai/providers/openai",
    "@vulkara/ai/providers/anthropic",
    "@vulkara/ai/providers/anthropic-compatible",
    "@vulkara/ai/providers/baseten",
    "@vulkara/ai/providers/cerebras",
    "@vulkara/ai/providers/cloudflare-ai-gateway",
    "@vulkara/ai/providers/cloudflare-workers-ai",
    "@vulkara/ai/providers/deepinfra",
    "@vulkara/ai/providers/deepseek",
    "@vulkara/ai/providers/fireworks",
    "@vulkara/ai/providers/openai-compatible",
    "@vulkara/ai/providers/google",
    "@vulkara/ai/providers/google/interactions",
    "@vulkara/ai/providers/groq",
    "@vulkara/ai/providers/mistral",
    "@vulkara/ai/providers/togetherai",
    "@vulkara/ai/providers/xai",
    "@vulkara/ai/providers/openrouter",
];
