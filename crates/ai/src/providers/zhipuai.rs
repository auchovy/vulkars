// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 智谱 AI 提供商 SDK。

use super::model;

define_provider! {
    marker: ZhipuAiSpec,
    id: "zhipuai",
    name: "Zhipu AI",
    description: "智谱 GLM 系列模型",
    base_url: "https://open.bigmodel.cn/api/paas/v4",
    models_url: None,
    env: &["ZHIPU_API_KEY"],
    models: &[
        model(
            "glm-5.4",
            "GLM-5.4",
            Some("glm"),
            "2026-11-23",
            1.19516,
            4.18306,
        ),
        model(
            "glm-5.3-flash",
            "GLM-5.3-Flash",
            Some("glm-flash"),
            "2026-08-26",
            0.11952,
            0.41831,
        ),
        model(
            "glm-4.7",
            "GLM-4.7",
            Some("glm"),
            "2025-12-22",
            0.44819,
            2.09153,
        ),
        model("glm-4.6", "GLM-4.6", Some("glm"), "2025-09-30", 0.6, 2.2),
    ],
    popular: true,
    recommended: false,
}
