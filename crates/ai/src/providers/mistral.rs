// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! Mistral 提供商 SDK。

use super::model;

define_provider! {
    marker: MistralSpec,
    id: "mistral",
    name: "Mistral",
    description: "Mistral 的 Mistral 系列模型",
    base_url: "https://api.mistral.ai/v1",
    models_url: None,
    env: &["MISTRAL_API_KEY"],
    models: &[
        model(
            "mistral-5-flash",
            "Mistral 5 Flash",
            Some("mistral-flash"),
            "2026-12-17",
            0.21,
            0.6,
        ),
        model(
            "mistral-5-nano",
            "Mistral 5 Nano",
            Some("mistral-nano"),
            "2026-12-17",
            0.105,
            0.3,
        ),
        model(
            "mistral-large-4",
            "Mistral Large 4",
            Some("mistral-large"),
            "2026-10-05",
            0.7,
            2.1,
        ),
    ],
    popular: false,
    recommended: false,
}
