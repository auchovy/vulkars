// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 月之暗面中国站提供商 SDK。

use super::model;

define_provider! {
    marker: MoonshotAiCnSpec,
    id: "moonshotai-cn",
    name: "Moonshot AI (China)",
    description: "月之暗面中国站的 Kimi 系列模型",
    base_url: "https://api.moonshot.cn/v1",
    models_url: None,
    env: &["MOONSHOT_API_KEY"],
    models: &[
        model(
            "kimi-k3.1-pro",
            "Kimi K3.1 Pro",
            Some("kimi-pro"),
            "2026-10-23",
            1.9437,
            10.1671,
        ),
        model(
            "kimi-k3",
            "Kimi K3",
            Some("kimi"),
            "2026-07-16",
            2.9879,
            14.9395,
        ),
        model(
            "kimi-k2.7-code",
            "Kimi K2.7 Code",
            Some("kimi-code"),
            "2026-06-12",
            0.9711,
            4.0337,
        ),
        model(
            "kimi-k2.6",
            "Kimi K2.6",
            Some("kimi"),
            "2026-04-20",
            0.9711,
            4.0337,
        ),
    ],
    popular: true,
    recommended: false,
}
