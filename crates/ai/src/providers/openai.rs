// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! OpenAI 提供商 SDK。

use super::model;

define_provider! {
    marker: OpenAiSpec,
    id: "openai",
    name: "OpenAI",
    description: "适合快速处理各类 AI 任务的 GPT 模型",
    base_url: "https://api.openai.com/v1",
    models_url: None,
    env: &["OPENAI_API_KEY"],
    models: &[
        model(
            "gpt-6-luna",
            "GPT-6 Luna",
            Some("gpt-luna"),
            "2026-09-22",
            0.1,
            0.5,
        ),
        model(
            "gpt-6.1-terra",
            "GPT-6.1 Terra",
            Some("gpt-terra"),
            "2026-10-26",
            1.0,
            5.0,
        ),
        model(
            "gpt-6.1-sol",
            "GPT-6.1 Sol",
            Some("gpt-sol"),
            "2026-09-29",
            2.0,
            10.0,
        ),
        model("gpt-5.6", "GPT-5.6", Some("gpt-sol"), "2026-07-09", 5.0, 30.0),
    ],
    popular: true,
    recommended: false,
}
