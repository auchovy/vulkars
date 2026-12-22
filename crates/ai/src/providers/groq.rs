// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! Groq 提供商 SDK。

use super::model;

define_provider! {
    marker: GroqSpec,
    id: "groq",
    name: "Groq",
    description: "Groq 高速推理托管模型",
    base_url: "https://api.groq.com/openai/v1",
    models_url: None,
    env: &["GROQ_API_KEY"],
    models: &[
        model(
            "qwen/qwen3.8-27b",
            "Qwen3.8 27B",
            Some("qwen"),
            "2026-08-14",
            0.8,
            4.0,
        ),
        model(
            "openai/gpt-oss-120b",
            "GPT OSS 120B",
            Some("gpt-oss"),
            "2025-08-05",
            0.33,
            0.71,
        ),
        model(
            "openai/gpt-oss-20b",
            "GPT OSS 20B",
            Some("gpt-oss"),
            "2025-08-05",
            0.17,
            0.36,
        ),
    ],
    popular: false,
    recommended: false,
}
