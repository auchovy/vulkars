// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 本地设置文件与模型可见性存储（对应 TS `settings.v3` 与全局 `model` 存储）。
//!
//! 桌面原生窗口没有浏览器的 `localStorage`，把设置与模型偏好写到用户配置目录下的
//! JSON 文件；读取失败或文件损坏时回退默认值，写入使用临时文件原子替换。

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::model::Settings;

/// 设置文件名。
const SETTINGS_FILE: &str = "settings.v3.json";
/// 模型可见性存储文件名（对应 TS `Persist.global("model")` 的键）。
const MODEL_FILE: &str = "model.json";

/// 单个模型在模型选择器中的可见性。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Visibility {
    Show,
    Hide,
}

/// 模型可见性记录（对应 TS `ModelState.user` 条目）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ModelVisibility {
    #[serde(rename = "providerID")]
    pub provider_id: String,
    #[serde(rename = "modelID")]
    pub model_id: String,
    pub visibility: Visibility,
    /// 保留同一条目的其余字段（例如 `favorite`），写回时不丢失。
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// 模型偏好存储（对应 TS `Persist.global("model")` 的 `ModelState`）。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ModelState {
    pub user: Vec<ModelVisibility>,
    /// 保留其余已知与未知字段，写回时不丢掉 Electron 端维护的数据。
    #[serde(flatten)]
    pub rest: BTreeMap<String, Value>,
}

impl ModelState {
    /// 模型是否可见；未记录时默认可见。
    pub fn visible(&self, provider_id: &str, model_id: &str) -> bool {
        self.user
            .iter()
            .find(|entry| entry.provider_id == provider_id && entry.model_id == model_id)
            .map(|entry| entry.visibility == Visibility::Show)
            .unwrap_or(true)
    }

    /// 设置单个模型的可见性。
    pub fn set_visible(&mut self, provider_id: &str, model_id: &str, visible: bool) {
        let visibility = if visible {
            Visibility::Show
        } else {
            Visibility::Hide
        };
        match self
            .user
            .iter_mut()
            .find(|entry| entry.provider_id == provider_id && entry.model_id == model_id)
        {
            Some(entry) => entry.visibility = visibility,
            None => self.user.push(ModelVisibility {
                provider_id: provider_id.to_owned(),
                model_id: model_id.to_owned(),
                visibility,
                extra: BTreeMap::new(),
            }),
        }
    }

    /// 把所有已知模型设为同一可见性。
    pub fn set_all_visible(&mut self, models: &[(String, String)], visible: bool) {
        for (provider_id, model_id) in models {
            self.set_visible(provider_id, model_id, visible);
        }
    }
}

/// 用户配置目录；`VULKARS_CONFIG_DIR` 优先，与后端配置文件保持同目录。
pub fn config_dir() -> std::path::PathBuf {
    if let Some(dir) = std::env::var_os("VULKARS_CONFIG_DIR").filter(|value| !value.is_empty()) {
        return std::path::PathBuf::from(dir);
    }
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(std::path::PathBuf::from)
        .unwrap_or_default();
    let xdg = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|value| !value.is_empty())
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| home.join(".config"));
    xdg.join("vulkars")
}

/// 读取 `settings.v3`；缺失或损坏时返回默认设置。
pub fn load_settings() -> Settings {
    let Ok(text) = std::fs::read_to_string(config_dir().join(SETTINGS_FILE)) else {
        return Settings::default();
    };
    Settings::from_json_str(&text)
}

/// 写入 `settings.v3`。
pub fn save_settings(settings: &Settings) -> Result<(), String> {
    write_json(&config_dir().join(SETTINGS_FILE), &settings.to_value())
}

/// 读取模型可见性存储；缺失或损坏时返回空状态。
pub fn load_model_state() -> ModelState {
    let Ok(text) = std::fs::read_to_string(config_dir().join(MODEL_FILE)) else {
        return ModelState::default();
    };
    serde_json::from_str(&text).unwrap_or_default()
}

/// 写入模型可见性存储。
pub fn save_model_state(state: &ModelState) -> Result<(), String> {
    let value =
        serde_json::to_value(state).map_err(|error| format!("序列化模型设置失败：{error}"))?;
    write_json(&config_dir().join(MODEL_FILE), &value)
}

/// 原子写入 JSON 文件：先写临时文件再重命名，避免中断留下半截文件。
fn write_json(path: &Path, value: &Value) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("创建配置目录 {} 失败：{error}", parent.display()))?;
    }
    let text = serde_json::to_string_pretty(value)
        .map_err(|error| format!("序列化设置失败：{error}"))?;
    let temp = path.with_extension("tmp");
    std::fs::write(&temp, text)
        .map_err(|error| format!("写入 {} 失败：{error}", temp.display()))?;
    std::fs::rename(&temp, path).map_err(|error| {
        let _ = std::fs::remove_file(&temp);
        format!("替换 {} 失败：{error}", path.display())
    })
}
