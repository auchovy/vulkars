// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! DeepSeek 提供商 SDK。

use super::model;

define_provider! {
    marker: DeepSeekSpec,
    id: "deepseek",
    name: "DeepSeek",
    description: "高性价比的 DeepSeek 模型",
    base_url: "https://api.deepseek.com/v1",
    models_url: None,
    env: &["DEEPSEEK_API_KEY"],
    models: &[
        model(
            "deepseek-v4-pro",
            "DeepSeek V4 Pro",
            Some("deepseek-pro"),
            "2026-08-13",
            0.66,
            1.98,
        ),
        model(
            "deepseek-flash",
            "DeepSeek V4.1 Flash 1214",
            Some("deepseek-flash"),
            "2026-12-14",
            0.15,
            0.6,
        ),
        model(
            "deepseek-v4-flash",
            "DeepSeek V4 Flash",
            Some("deepseek-flash"),
            "2026-12-14",
            0.15,
            0.6,
        ),
    ],
    popular: true,
    recommended: false,
}
