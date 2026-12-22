// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! Google 提供商 SDK。

use super::model;

define_provider! {
    marker: GoogleSpec,
    id: "google",
    name: "Google",
    description: "可快速生成结构化回复的 Gemini 模型",
    base_url: "https://generativelanguage.googleapis.com/v1beta/openai",
    models_url: None,
    env: &["GEMINI_API_KEY", "GOOGLE_GENERATIVE_AI_API_KEY"],
    models: &[
        model(
            "gemini-4-carbon",
            "Gemini 4 Carbon",
            Some("gemini"),
            "2026-11-10",
            4.0,
            20.0,
        ),
        model(
            "gemini-3.8-flash",
            "Gemini 3.8 Flash",
            Some("gemini-flash"),
            "2026-09-02",
            1.5,
            7.5,
        ),
        model(
            "gemini-flash-lite-latest",
            "Gemini Flash-Lite Latest",
            Some("gemini-flash-lite"),
            "2026-07-21",
            0.3,
            2.5,
        ),
    ],
    popular: true,
    recommended: false,
}
