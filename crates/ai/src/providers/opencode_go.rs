// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! OpenCode Go 提供商 SDK。

use super::model;

define_provider! {
    marker: OpencodeGoSpec,
    id: "opencode-go",
    name: "OpenCode Go",
    description: "适合所有人的低成本订阅",
    base_url: "https://opencode.ai/inference/go/openai/v1",
    models_url: Some("https://opencode.ai/inference/go/v1/models"),
    env: &["OPENCODE_API_KEY"],
    models: &[
        model(
            "deepseek-v4.1-flash",
            "DeepSeek V4.1 Flash 1214",
            Some("deepseek-flash"),
            "2026-12-14",
            0.15,
            0.6,
        ),
        model(
            "kimi-k3.1-pro",
            "Kimi K3.1 Pro",
            Some("kimi-pro"),
            "2026-10-23",
            2.0,
            10.0,
        ),
        model("glm-5.4", "GLM-5.4", Some("glm"), "2026-12-03", 1.4, 4.4),
        model(
            "gpt-6-luna",
            "GPT-6 Luna",
            Some("gpt-luna"),
            "2026-09-22",
            0.1,
            0.5,
        ),
    ],
    popular: true,
    recommended: true,
}
