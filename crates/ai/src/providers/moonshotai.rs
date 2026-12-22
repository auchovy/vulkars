// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! Moonshot AI 提供商 SDK。

use super::model;

define_provider! {
    marker: MoonshotAiSpec,
    id: "moonshotai",
    name: "Moonshot AI",
    description: "月之暗面的 Kimi 系列模型",
    base_url: "https://api.moonshot.ai/v1",
    models_url: None,
    env: &["MOONSHOT_API_KEY"],
    models: &[
        model(
            "kimi-k3.1-pro",
            "Kimi K3.1 Pro",
            Some("kimi-pro"),
            "2026-10-23",
            2.0,
            10.0,
        ),
        model("kimi-k3", "Kimi K3", Some("kimi"), "2026-07-16", 3.0, 15.0),
        model(
            "kimi-k2.7-code",
            "Kimi K2.7 Code",
            Some("kimi-code"),
            "2026-06-12",
            0.95,
            4.0,
        ),
        model(
            "kimi-k2.6",
            "Kimi K2.6",
            Some("kimi"),
            "2026-04-20",
            0.95,
            4.0,
        ),
    ],
    popular: true,
    recommended: false,
}
