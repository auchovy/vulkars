// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 客户端设置与模型可见性的本地持久化。
//!
//! 设置统一存进客户端自己的 SQLite 数据库（`setting` 表），替代旧版
//! `settings.v3.json` 与 `model.json`。数据库没有对应记录时，才读取旧版
//! JSON 文件并迁移进数据库，避免旧文件覆盖用户已经保存的新设置。

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::runtime::MODEL_KEY;

use super::model::{SETTINGS_KEY, Settings};

/// 旧版设置文件名（仅作为迁移来源）。
const LEGACY_SETTINGS_FILE: &str = "settings.v3.json";
/// 旧版模型可见性文件名（仅作为迁移来源）。
const LEGACY_MODEL_FILE: &str = "model.json";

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

/// 读取设置：优先客户端数据库；无记录时迁移旧版 `settings.v3.json`。
pub fn load_settings() -> Settings {
    if let Ok(Some(text)) = store::settings::get(SETTINGS_KEY) {
        return Settings::from_json_str(&text);
    }
    let Some(text) = read_legacy(LEGACY_SETTINGS_FILE) else {
        return Settings::default();
    };
    let settings = Settings::from_json_str(&text);
    // 旧文件只在数据库没有记录时写入一次，迁移失败时下次启动再试。
    let _ = store::settings::set(SETTINGS_KEY, &text);
    settings
}

/// 把设置写入客户端数据库。
pub fn save_settings(settings: &Settings) -> Result<(), String> {
    store::settings::set(SETTINGS_KEY, &settings.to_json_string())
        .map_err(|error| error.to_string())
}

/// 读取模型可见性存储：优先客户端数据库；无记录时迁移旧版 `model.json`。
pub fn load_model_state() -> ModelState {
    if let Ok(Some(text)) = store::settings::get(MODEL_KEY) {
        return serde_json::from_str(&text).unwrap_or_default();
    }
    let Some(text) = read_legacy(LEGACY_MODEL_FILE) else {
        return ModelState::default();
    };
    let state = serde_json::from_str(&text).unwrap_or_default();
    let _ = store::settings::set(MODEL_KEY, &text);
    state
}

/// 把模型可见性存储写入客户端数据库。
pub fn save_model_state(state: &ModelState) -> Result<(), String> {
    let text =
        serde_json::to_string(state).map_err(|error| format!("序列化模型设置失败：{error}"))?;
    store::settings::set(MODEL_KEY, &text).map_err(|error| error.to_string())
}

/// 读取旧版 JSON 文件原文；文件缺失或不可读时返回 `None`。
fn read_legacy(file: &str) -> Option<String> {
    std::fs::read_to_string(store::paths::config_dir().join(file)).ok()
}
