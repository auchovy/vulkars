// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 桌面主进程的本地应用设置。
//!
//! 字段对应 `packages/desktop/src/main/storage/keys.ts` 中的设置键；模型、
//! provider 等运行配置属于 [`crate::config`]，这里只放界面与服务偏好。

use serde::{Deserialize, Serialize};

/// 本地应用设置；缺省字段表示尚未写入，由调用方使用默认值。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AppSettings {
    #[serde(
        rename = "firstLaunchOnboardingComplete",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub first_launch_onboarding_complete: Option<bool>,
    #[serde(
        rename = "pinchZoomEnabled",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub pinch_zoom_enabled: Option<bool>,
    #[serde(rename = "zoomLevel", default, skip_serializing_if = "Option::is_none")]
    pub zoom_level: Option<f64>,
    #[serde(
        rename = "spellcheckEnabled",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub spellcheck_enabled: Option<bool>,
    #[serde(
        rename = "spellcheckLanguages",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub spellcheck_languages: Option<Vec<String>>,
    #[serde(
        rename = "backgroundColor",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub background_color: Option<String>,
}
