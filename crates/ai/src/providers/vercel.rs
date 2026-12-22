// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! Vercel AI Gateway 提供商 SDK。

use super::model;

define_provider! {
    marker: VercelSpec,
    id: "vercel",
    name: "Vercel AI Gateway",
    description: "通过智能路由统一使用 AI 模型",
    base_url: "https://ai-gateway.vercel.sh/v1",
    models_url: None,
    env: &["AI_GATEWAY_API_KEY"],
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
            "anthropic/claude-opus-5",
            "Claude Opus 5",
            Some("claude-opus"),
            "2026-07-24",
            5.0,
            25.0,
        ),
        model(
            "anthropic/claude-haiku-4.5",
            "Claude Haiku 4.5",
            Some("claude-haiku"),
            "2025-10-15",
            1.0,
            5.0,
        ),
    ],
    popular: false,
    recommended: false,
}
