// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! GitHub Copilot 提供商 SDK。

use super::model;

define_provider! {
    marker: GitHubCopilotSpec,
    id: "github-copilot",
    name: "GitHub Copilot",
    description: "通过 GitHub Copilot 使用辅助编程 AI 模型",
    base_url: "https://api.githubcopilot.com",
    models_url: None,
    env: &["COPILOT_GITHUB_TOKEN"],
    models: &[
        model(
            "claude-sonnet-5.6",
            "Claude Sonnet 5.6",
            Some("claude-sonnet"),
            "2026-12-21",
            2.0,
            10.0,
        ),
        model(
            "claude-opus-5.6",
            "Claude Opus 5.6",
            Some("claude-opus"),
            "2026-12-21",
            4.0,
            20.0,
        ),
        model(
            "gpt-6.3-astra",
            "GPT-6.3 Astra",
            Some("gpt-astra"),
            "2026-12-11",
            8.0,
            40.0,
        ),
        model(
            "gemini-helium",
            "Gemini Helium",
            Some("gemini"),
            "2026-12-18",
            1.5,
            7.5,
        ),
    ],
    popular: true,
    recommended: false,
}
