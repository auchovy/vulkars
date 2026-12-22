// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 配置补丁写入（对应 TS `Config.update`）。
//!
//! 补丁只改目标 JSONC 文档节点，保留无关内容与注释；每个 provider 落到已经
//! 声明它的文件，其余字段写入默认目标（最后一个已有全局文件或 `vulkara.jsonc`）。

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use protocol::config::ConfigPatch;
use serde_json::{Map, Value, json};

use super::discovery;
use super::jsonc::Document;
use crate::error::KernelError;

/// 应用配置补丁；返回任一文稿内容是否发生变化。
pub(crate) fn apply_patch(global: &Path, patch: &ConfigPatch) -> Result<bool, KernelError> {
    let existing: Vec<PathBuf> = discovery::NAMES
        .iter()
        .map(|name| global.join(name))
        .filter(|path| path.is_file())
        .collect();
    let fallback = existing
        .last()
        .cloned()
        .unwrap_or_else(|| global.join("vulkara.jsonc"));
    let mut files = existing.clone();
    if !files.contains(&fallback) {
        files.push(fallback.clone());
    }

    let mut texts: BTreeMap<PathBuf, String> = BTreeMap::new();
    for file in &files {
        let text = fs::read_to_string(file).unwrap_or_else(|_| "{}\n".to_owned());
        texts.insert(file.clone(), text);
    }

    let provider_ids: Vec<String> = patch
        .providers
        .as_ref()
        .map(|providers| providers.keys().cloned().collect())
        .unwrap_or_default();
    let mut assigned: BTreeMap<PathBuf, Vec<String>> = BTreeMap::new();
    for id in &provider_ids {
        let home = files
            .iter()
            .find(|file| {
                texts
                    .get(*file)
                    .and_then(|text| jsonc_value(text))
                    .is_some_and(|value| provider_section_key(&value, id).is_some())
            })
            .cloned()
            .unwrap_or_else(|| fallback.clone());
        assigned.entry(home).or_default().push(id.clone());
    }

    let touches = patch
        .plugins
        .as_ref()
        .is_some_and(|plugins| !plugins.is_empty())
        || patch.shell.is_some()
        || patch.model.is_some()
        || patch.memory.is_some();
    let mut changed = false;
    for file in &files {
        let ids = assigned.get(file).map(Vec::as_slice).unwrap_or(&[]);
        let primary = file == &fallback;
        if ids.is_empty() && !(primary && touches) {
            continue;
        }
        let original = texts
            .get(file)
            .cloned()
            .unwrap_or_else(|| "{}\n".to_owned());
        let rendered = render(&original, patch, ids, primary)?;
        if rendered == original {
            continue;
        }
        let updated = if rendered.ends_with('\n') {
            rendered
        } else {
            format!("{rendered}\n")
        };
        if let Some(parent) = file.parent() {
            fs::create_dir_all(parent)
                .map_err(|error| KernelError::Storage(format!("create config dir: {error}")))?;
        }
        fs::write(file, updated).map_err(|error| {
            KernelError::Storage(format!("write config {}: {error}", file.display()))
        })?;
        changed = true;
    }
    Ok(changed)
}

fn render(
    original: &str,
    patch: &ConfigPatch,
    ids: &[String],
    primary: bool,
) -> Result<String, KernelError> {
    let mut document = Document::new(original).map_err(|error| {
        KernelError::InvalidRequest(format!("invalid config document: {error}"))
    })?;

    if primary
        && patch
            .plugins
            .as_ref()
            .is_some_and(|plugins| !plugins.is_empty())
    {
        let value = document.value();
        let legacy: Vec<String> = string_array(value.get("plugin"));
        let declared: Vec<String> = string_array(value.get("plugins"));
        let mut merged: Vec<String> = Vec::new();
        for item in legacy.iter().chain(declared.iter()) {
            if !merged.contains(item) {
                merged.push(item.clone());
            }
        }
        let added = patch.plugins.clone().unwrap_or_default();
        for plugin in &added {
            if !merged.contains(plugin) {
                merged.push(plugin.clone());
            }
        }
        merged
            .retain(|item| !(item.starts_with('-') && added.iter().any(|name| name == &item[1..])));
        document
            .set_member(&[], "plugins", &json!(merged))
            .map_err(config_error)?;
        if !legacy.is_empty() {
            document
                .remove_member(&[], "plugin")
                .map_err(config_error)?;
        }
    }

    if primary {
        if let Some(shell) = &patch.shell {
            match shell {
                Some(value) => document
                    .set_member(&[], "shell", &json!(value))
                    .map_err(config_error)?,
                None => document.remove_member(&[], "shell").map_err(config_error)?,
            }
        }
        if let Some(model) = &patch.model {
            match model {
                Some(value) => {
                    let encoded = serde_json::to_value(value)
                        .map_err(|error| config_error(error.to_string()))?;
                    document
                        .set_member(&[], "model", &encoded)
                        .map_err(config_error)?;
                }
                None => document.remove_member(&[], "model").map_err(config_error)?,
            }
        }
        if let Some(memory) = &patch.memory {
            match memory {
                Some(config) => {
                    let current = document
                        .value()
                        .get("memory")
                        .and_then(Value::as_object)
                        .cloned()
                        .unwrap_or_default();
                    let overlay = serde_json::to_value(config)
                        .map_err(|error| config_error(error.to_string()))?
                        .as_object()
                        .cloned()
                        .unwrap_or_default();
                    let mut merged = current;
                    merged.extend(overlay);
                    document
                        .set_member(&[], "memory", &Value::Object(merged))
                        .map_err(config_error)?;
                }
                None => document
                    .remove_member(&[], "memory")
                    .map_err(config_error)?,
            }
        }
    }

    for id in ids {
        let patch_value = patch
            .providers
            .as_ref()
            .and_then(|providers| providers.get(id))
            .cloned()
            .flatten();
        let current = document.value();
        let key = provider_section_key(&current, id)
            .map(str::to_owned)
            .unwrap_or_else(|| provider_section(&current).to_owned());
        match patch_value {
            None => document
                .remove_member(&[key.as_str()], id)
                .map_err(config_error)?,
            Some(value) => {
                let encoded = serde_json::to_value(&value)
                    .map_err(|error| config_error(error.to_string()))?;
                let base = current
                    .get(&key)
                    .and_then(Value::as_object)
                    .and_then(|section| section.get(id));
                let merged = if key == "provider" {
                    merge_legacy_provider(base, &encoded)
                } else {
                    merge_provider(base, &encoded)
                };
                document
                    .set_member(&[key.as_str()], id, &merged)
                    .map_err(config_error)?;
            }
        }
    }
    Ok(document.text().to_owned())
}

fn jsonc_value(text: &str) -> Option<Value> {
    super::jsonc::parse(text).ok()
}

fn provider_section_key<'a>(value: &'a Value, id: &str) -> Option<&'a str> {
    for key in ["providers", "provider"] {
        if value
            .get(key)
            .and_then(Value::as_object)
            .is_some_and(|section| section.contains_key(id))
        {
            return Some(key);
        }
    }
    None
}

fn provider_section(value: &Value) -> &'static str {
    for key in ["providers", "provider"] {
        if value.get(key).is_some_and(Value::is_object) {
            return key;
        }
    }
    "providers"
}

fn string_array(value: Option<&Value>) -> Vec<String> {
    value
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

fn object_of(value: Option<&Value>) -> Map<String, Value> {
    value
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default()
}

/// provider 浅合并；`settings` 合并一层，`models` 替换但空对象保留文档原有条目。
fn merge_provider(base: Option<&Value>, patch: &Value) -> Value {
    let mut raw = object_of(base);
    let patch = patch.as_object().cloned().unwrap_or_default();
    if let Some(models) = patch.get("models") {
        raw.insert("models".to_owned(), merge_models(raw.get("models"), models));
    }
    let settings = match (
        raw.get("settings").and_then(Value::as_object),
        patch.get("settings").and_then(Value::as_object),
    ) {
        (None, None) => None,
        (base, overlay) => {
            let mut merged = base.cloned().unwrap_or_default();
            if let Some(overlay) = overlay {
                merged.extend(overlay.clone());
            }
            Some(Value::Object(merged))
        }
    };
    for (key, value) in patch {
        if key == "models" || key == "settings" {
            continue;
        }
        raw.insert(key.clone(), value.clone());
    }
    if let Some(settings) = settings {
        raw.insert("settings".to_owned(), settings);
    }
    Value::Object(raw)
}

/// v1 provider 条目：`npm`/`options`/`api` 等别名保持与旧解码器一致。
fn merge_legacy_provider(base: Option<&Value>, patch: &Value) -> Value {
    let mut raw = object_of(base);
    let mut patch = patch.as_object().cloned().unwrap_or_default();
    let package = patch.remove("package");
    let settings = patch.remove("settings");
    let headers = patch.remove("headers");
    let body = patch.remove("body");
    let models = patch.remove("models");
    patch.remove("canonical");
    patch.remove("compatibility");
    for (key, value) in patch {
        raw.insert(key, value);
    }
    if let Some(package) = package {
        if !raw.contains_key("npm") {
            if let Some(name) = package.as_str() {
                let name = name.strip_prefix("aisdk:").unwrap_or(name);
                raw.insert("npm".to_owned(), Value::String(name.to_owned()));
            }
        }
    }
    if settings.is_some() || headers.is_some() || body.is_some() {
        let mut options = object_of(raw.get("options"));
        if let Some(Value::Object(settings)) = &settings {
            options.extend(settings.clone());
        }
        if let Some(headers) = headers {
            options.insert("headers".to_owned(), headers);
        }
        if let Some(body) = body {
            options.insert("body".to_owned(), body);
        }
        raw.insert("options".to_owned(), Value::Object(options));
    }
    if raw.contains_key("api") {
        if let Some(base_url) = settings
            .as_ref()
            .and_then(Value::as_object)
            .and_then(|settings| settings.get("baseURL"))
            .and_then(Value::as_str)
        {
            raw.insert("api".to_owned(), Value::String(base_url.to_owned()));
        }
    }
    if let Some(models) = models {
        raw.insert(
            "models".to_owned(),
            merge_models(raw.get("models"), &models),
        );
    }
    Value::Object(raw)
}

fn merge_models(raw_models: Option<&Value>, patch_models: &Value) -> Value {
    let mut merged = Map::new();
    if let Some(patch_models) = patch_models.as_object() {
        let raw_models = raw_models.and_then(Value::as_object);
        for (id, entry) in patch_models {
            let empty = entry.as_object().is_some_and(Map::is_empty);
            let value = if empty {
                raw_models
                    .and_then(|models| models.get(id))
                    .cloned()
                    .unwrap_or_else(|| entry.clone())
            } else {
                entry.clone()
            };
            merged.insert(id.clone(), value);
        }
    }
    Value::Object(merged)
}

fn config_error(error: String) -> KernelError {
    KernelError::InvalidRequest(format!("config update failed: {error}"))
}
