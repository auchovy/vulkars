// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! xAI 提供商 SDK。

use super::model;

define_provider! {
    marker: XaiSpec,
    id: "xai",
    name: "xAI",
    description: "xAI 的 Grok 系列模型",
    base_url: "https://api.x.ai/v1",
    models_url: None,
    env: &["XAI_API_KEY"],
    models: &[
        model("grok-4.7", "Grok 4.7", Some("grok"), "2026-09-21", 2.0, 6.0),
        model("grok-4.6", "Grok 4.6", Some("grok"), "2026-08-12", 2.0, 6.0),
        model("grok-4.5", "Grok 4.5", Some("grok"), "2026-07-08", 2.0, 6.0),
    ],
    popular: false,
    recommended: false,
}
