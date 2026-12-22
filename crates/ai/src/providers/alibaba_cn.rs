// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 阿里云百炼中国站提供商 SDK。

use super::model;

define_provider! {
    marker: AlibabaCnSpec,
    id: "alibaba-cn",
    name: "Alibaba (China)",
    description: "阿里云百炼中国站的 Qwen 等模型",
    base_url: "https://dashscope.aliyuncs.com/compatible-mode/v1",
    models_url: None,
    env: &["DASHSCOPE_API_KEY"],
    models: &[
        model(
            "qwen3.7-max",
            "Qwen3.7 Max",
            Some("qwen-max"),
            "2026-05-21",
            1.65,
            4.951,
        ),
        model(
            "qwen4-max",
            "Qwen4 Max",
            Some("qwen-max"),
            "2026-11-16",
            1.497163,
            4.491489,
        ),
        model(
            "qwen3.6-plus",
            "Qwen3.6 Plus",
            Some("qwen-plus"),
            "2026-04-02",
            0.276,
            1.651,
        ),
        model(
            "deepseek-v4.1-flash-1214",
            "DeepSeek V4.1 Flash 1214",
            Some("deepseek-flash"),
            "2026-12-14",
            0.298429,
            1.193717,
        ),
    ],
    popular: true,
    recommended: false,
}
