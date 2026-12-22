// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 阿里云百炼国际站提供商 SDK。

use super::model;

define_provider! {
    marker: AlibabaSpec,
    id: "alibaba",
    name: "Alibaba",
    description: "阿里云百炼国际站的 Qwen 等模型",
    base_url: "https://dashscope-intl.aliyuncs.com/compatible-mode/v1",
    models_url: None,
    env: &["DASHSCOPE_API_KEY"],
    models: &[
        model(
            "qwen3.7-max",
            "Qwen3.7 Max",
            Some("qwen-max"),
            "2026-05-21",
            2.5,
            7.5,
        ),
        model(
            "qwen4-max",
            "Qwen4 Max",
            Some("qwen-max"),
            "2026-11-16",
            1.413,
            4.24,
        ),
        model(
            "qwen3.6-plus",
            "Qwen3.6 Plus",
            Some("qwen-plus"),
            "2026-04-02",
            0.5,
            3.0,
        ),
        model(
            "deepseek-v4.1-flash-1214",
            "DeepSeek V4.1 Flash 1214",
            Some("deepseek-flash"),
            "2026-12-14",
            0.3,
            1.2,
        ),
    ],
    popular: true,
    recommended: false,
}
