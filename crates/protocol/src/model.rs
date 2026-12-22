// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

/// 模型提供商标识。
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ProviderId(String);

impl ProviderId {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ProviderId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<String> for ProviderId {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<&str> for ProviderId {
    fn from(value: &str) -> Self {
        Self(value.to_owned())
    }
}

/// 一次推理使用的模型引用（对应 TS `Model.Ref`）。
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ModelRef {
    pub provider: ProviderId,
    pub model: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variant: Option<String>,
}

impl ModelRef {
    pub fn new(provider: impl Into<ProviderId>, model: impl Into<String>) -> Self {
        Self {
            provider: provider.into(),
            model: model.into(),
            variant: None,
        }
    }

    /// 解析 `provider/model#variant`；provider 不能含 `/` 或 `#`，variant 不能为空或含 `#`。
    pub fn parse(input: &str) -> Option<Self> {
        let provider_end = input.find('/')?;
        let provider = &input[..provider_end];
        let rest = &input[provider_end + 1..];
        if provider.is_empty() || provider.contains('#') {
            return None;
        }
        let (model, variant) = match rest.find('#') {
            Some(index) => (&rest[..index], Some(&rest[index + 1..])),
            None => (rest, None),
        };
        if model.is_empty() {
            return None;
        }
        if let Some(variant) = variant {
            if variant.is_empty() || variant.contains('#') {
                return None;
            }
        }
        Some(Self {
            provider: ProviderId::new(provider),
            model: model.to_owned(),
            variant: variant.map(str::to_owned),
        })
    }
}

/// 模型报告的 token 用量。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenUsage {
    #[serde(default)]
    pub input_tokens: u64,
    #[serde(default)]
    pub output_tokens: u64,
    #[serde(default)]
    pub reasoning_tokens: u64,
    #[serde(default)]
    pub cache_read_tokens: u64,
    #[serde(default)]
    pub cache_write_tokens: u64,
}

impl TokenUsage {
    /// 提示词侧 token：未缓存输入加缓存读写。
    pub fn prompt_tokens(&self) -> u64 {
        self.input_tokens
            .saturating_add(self.cache_read_tokens)
            .saturating_add(self.cache_write_tokens)
    }

    /// 输出侧 token：正文加推理。
    pub fn output_total(&self) -> u64 {
        self.output_tokens.saturating_add(self.reasoning_tokens)
    }

    /// 全部 token 用量。
    pub fn total(&self) -> u64 {
        self.prompt_tokens().saturating_add(self.output_total())
    }

    /// 把另一份用量逐项累加到自身。
    pub fn accumulate(&mut self, other: &Self) {
        self.input_tokens = self.input_tokens.saturating_add(other.input_tokens);
        self.output_tokens = self.output_tokens.saturating_add(other.output_tokens);
        self.reasoning_tokens = self.reasoning_tokens.saturating_add(other.reasoning_tokens);
        self.cache_read_tokens = self.cache_read_tokens.saturating_add(other.cache_read_tokens);
        self.cache_write_tokens = self
            .cache_write_tokens
            .saturating_add(other.cache_write_tokens);
    }
}

/// 配置与事件中的模型选择；读取时兼容 `provider/model#variant` 短字符串。
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize)]
pub struct ModelSelection {
    #[serde(rename = "providerID")]
    pub provider_id: ProviderId,
    pub model: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variant: Option<String>,
}

impl ModelSelection {
    pub fn new(provider: impl Into<ProviderId>, model: impl Into<String>) -> Self {
        Self {
            provider_id: provider.into(),
            model: model.into(),
            variant: None,
        }
    }

    pub fn parse(input: &str) -> Option<Self> {
        ModelRef::parse(input).map(Self::from)
    }
}

impl<'de> Deserialize<'de> for ModelSelection {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Repr {
            Short(String),
            Explicit(Explicit),
        }

        #[derive(Deserialize)]
        struct Explicit {
            #[serde(rename = "providerID")]
            provider_id: ProviderId,
            model: String,
            #[serde(default)]
            variant: Option<String>,
        }

        match Repr::deserialize(deserializer)? {
            Repr::Short(input) => ModelSelection::parse(&input).ok_or_else(|| {
                serde::de::Error::custom(format!("invalid model reference: {input}"))
            }),
            Repr::Explicit(explicit) => Ok(Self {
                provider_id: explicit.provider_id,
                model: explicit.model,
                variant: explicit.variant,
            }),
        }
    }
}

impl From<ModelRef> for ModelSelection {
    fn from(value: ModelRef) -> Self {
        Self {
            provider_id: value.provider,
            model: value.model,
            variant: value.variant,
        }
    }
}

impl From<ModelSelection> for ModelRef {
    fn from(value: ModelSelection) -> Self {
        Self {
            provider: value.provider_id,
            model: value.model,
            variant: value.variant,
        }
    }
}

/// 模型未配置上下文上限时假定的常见窗口大小（TS `UNKNOWN_WINDOW`）。
pub const UNKNOWN_CONTEXT_WINDOW: u64 = 200_000;

/// 模型上下文与输出 token 上限。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelLimit {
    #[serde(default)]
    pub context: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input: Option<u64>,
    #[serde(default)]
    pub output: u64,
}

fn default_true() -> bool {
    true
}

fn default_input_capabilities() -> Vec<String> {
    vec!["text".to_owned(), "image".to_owned()]
}

fn default_output_capabilities() -> Vec<String> {
    vec!["text".to_owned()]
}

/// 模型支持的能力描述（对应 TS `Model.Capabilities`）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelCapabilities {
    #[serde(default = "default_true")]
    pub tools: bool,
    #[serde(default = "default_input_capabilities")]
    pub input: Vec<String>,
    #[serde(default = "default_output_capabilities")]
    pub output: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperature: Option<bool>,
}

impl Default for ModelCapabilities {
    fn default() -> Self {
        Self {
            tools: true,
            input: default_input_capabilities(),
            output: default_output_capabilities(),
            temperature: None,
        }
    }
}

/// 模型生命周期状态。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelStatus {
    Alpha,
    Beta,
    Deprecated,
    Active,
}

/// 模型与 provider 兼容覆盖（对应 TS `Model.Compatibility` 与 `Provider.Compatibility`）。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Compatibility {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning_field: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub require_reasoning: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_tokens_field: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub require_finish_reason: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub require_assistant_after_tool: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub supports_prompt_cache_key: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stream_usage: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_format: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub supports_thinking_block_binding: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub supports_effort_updates: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media_input: Option<String>,
}

/// provider 或模型级的请求覆盖项（对应 TS `Provider.Overlays`）。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ProviderRequest {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub settings: BTreeMap<String, Value>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub headers: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub body: BTreeMap<String, Value>,
}

/// 模型变体（对应 TS `Model.Variant`）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ModelVariant {
    pub id: String,
    #[serde(flatten)]
    pub overlays: ProviderRequest,
}

/// 模型发布时间（Unix 毫秒）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ModelTime {
    #[serde(default)]
    pub released: f64,
}

/// 按上下文长度分档的定价（对应 TS `Model.Cost.tier`）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelCostTier {
    #[serde(rename = "type")]
    pub kind: String,
    pub size: u64,
}

/// 提示缓存读写定价（美元/百万 token）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ModelCostCache {
    #[serde(default)]
    pub read: f64,
    #[serde(default)]
    pub write: f64,
}

/// 模型定价（美元/百万 token）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ModelCost {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tier: Option<ModelCostTier>,
    pub input: f64,
    pub output: f64,
    #[serde(default)]
    pub cache: ModelCostCache,
}

/// 模型目录中的模型信息（对应 TS `Model.Info`）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ModelInfo {
    pub id: String,
    #[serde(rename = "modelID")]
    pub model_id: String,
    #[serde(rename = "providerID")]
    pub provider_id: ProviderId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub canonical: Option<ProviderId>,
    #[serde(rename = "type", default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub family: Option<String>,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compatibility: Option<Compatibility>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub package: Option<String>,
    #[serde(flatten)]
    pub overlays: ProviderRequest,
    pub capabilities: ModelCapabilities,
    #[serde(default)]
    pub variants: Vec<ModelVariant>,
    pub time: ModelTime,
    #[serde(default)]
    pub cost: Vec<ModelCost>,
    pub status: ModelStatus,
    pub enabled: bool,
    pub limit: ModelLimit,
}

/// provider 启用状态（对应 TS `Provider.Activation`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderActivation {
    Auto,
    Enabled,
    Disabled,
}

/// provider 目录信息（对应 TS `Provider.Info`）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProviderInfo {
    pub id: ProviderId,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub canonical: Option<ProviderId>,
    #[serde(
        rename = "integrationID",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub integration_id: Option<String>,
    pub activation: ProviderActivation,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub package: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub env: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compatibility: Option<Compatibility>,
    #[serde(flatten)]
    pub overlays: ProviderRequest,
}

/// 模型响应的结束原因（对应 TS `LLM.FinishReason`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FinishReason {
    Stop,
    Length,
    ToolCalls,
    ContentFilter,
    Error,
    Unknown,
}
