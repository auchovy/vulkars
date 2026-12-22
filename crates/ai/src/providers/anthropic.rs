// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! Anthropic 提供商 SDK。

use super::model;

define_provider! {
    marker: AnthropicSpec,
    id: "anthropic",
    name: "Anthropic",
    description: "通过 API 密钥直接使用 Claude 模型",
    base_url: "https://api.anthropic.com/v1",
    models_url: None,
    env: &["ANTHROPIC_API_KEY"],
    models: &[
        model(
            "claude-sonnet-5-6",
            "Claude Sonnet 5.6",
            Some("claude-sonnet"),
            "2026-12-21",
            2.0,
            10.0,
        ),
        model(
            "claude-opus-5-6",
            "Claude Opus 5.6",
            Some("claude-opus"),
            "2026-12-21",
            4.0,
            20.0,
        ),
        model(
            "claude-haiku-5-5",
            "Claude Haiku 5.5",
            Some("claude-haiku"),
            "2026-10-07",
            0.1,
            0.5,
        ),
    ],
    popular: true,
    recommended: false,
}
