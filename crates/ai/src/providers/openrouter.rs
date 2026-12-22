// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! OpenRouter 提供商 SDK。

use super::model;

define_provider! {
    marker: OpenRouterSpec,
    id: "openrouter",
    name: "OpenRouter",
    description: "通过一个提供商使用所有受支持的模型",
    base_url: "https://openrouter.ai/api/v1",
    models_url: None,
    env: &["OPENROUTER_API_KEY"],
    models: &[
        model(
            "anthropic/claude-sonnet-5.6",
            "Claude Sonnet 5.6",
            Some("claude-sonnet"),
            "2026-12-21",
            2.0,
            10.0,
        ),
        model(
            "anthropic/claude-opus-5.6",
            "Claude Opus 5.6",
            Some("claude-opus"),
            "2026-12-21",
            4.0,
            20.0,
        ),
        model(
            "openai/gpt-6.1-terra",
            "GPT-6.1 Terra",
            Some("gpt-terra"),
            "2026-10-26",
            1.0,
            5.0,
        ),
        model(
            "openai/gpt-6.2-sol",
            "GPT-6.2 Sol",
            Some("gpt-sol"),
            "2026-11-17",
            2.0,
            10.0,
        ),
    ],
    popular: false,
    recommended: false,
}
