// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 插件扁平配置的声明校验、归一化与 `config.json` 读写（对应 TS `packages/vkx/src/configuration.ts`）。
//!
//! 声明只允许 string、number、boolean 与字符串数组，避免嵌套对象；写入采用「临时文件 + rename」
//! 的原子替换，读到的非法文件按空配置处理。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use protocol::plugin::{
    ArrayItems, ArrayItemType, ConfigurationProperty, PluginConfiguration, PropertyType,
};
use serde_json::{Map, Value};

use crate::VkxError;

/// 读取到的扁平配置值集合。
pub type ConfigurationValues = Map<String, Value>;

/// 判断一个未知 JSON 是否是合法的配置声明。
pub fn is_configuration(input: &Value) -> bool {
    let Some(object) = input.as_object() else {
        return false;
    };
    if let Some(title) = object.get("title") {
        if !title.is_string() {
            return false;
        }
    }
    let Some(properties) = object.get("properties").and_then(Value::as_object) else {
        return false;
    };
    properties.values().all(is_property)
}

/// 校验单项配置声明；默认值必须满足声明的类型与枚举约束。
pub fn is_property(input: &Value) -> bool {
    let Some(property) = input.as_object() else {
        return false;
    };
    let kind = property.get("type").and_then(Value::as_str);
    let Some(kind) = kind.filter(|kind| {
        matches!(*kind, "string" | "number" | "boolean" | "array")
    }) else {
        return false;
    };
    if let Some(options) = property.get("enum") {
        if kind != "string" {
            return false;
        }
        let Some(items) = options.as_array() else {
            return false;
        };
        if !items.iter().all(Value::is_string) {
            return false;
        }
    }
    if let Some(items) = property.get("items") {
        if kind != "array" {
            return false;
        }
        let Some(items) = items.as_object() else {
            return false;
        };
        if items.get("type").and_then(Value::as_str) != Some("string") {
            return false;
        }
    }
    property
        .get("default")
        .map_or(true, |value| matches_property(property, kind, value))
}

/// 用已解析的属性声明校验一个运行期值。
pub(crate) fn validate_property_value(
    property: &ConfigurationProperty,
    value: &Value,
) -> bool {
    match property.kind {
        PropertyType::Array => value
            .as_array()
            .is_some_and(|items| items.iter().all(Value::is_string)),
        PropertyType::Number => value.as_f64().is_some_and(f64::is_finite),
        PropertyType::Boolean => value.is_boolean(),
        PropertyType::String => {
            let Some(text) = value.as_str() else {
                return false;
            };
            property
                .options
                .as_ref()
                .map_or(true, |options| options.iter().any(|option| option == text))
        }
    }
}

fn matches_property(
    property: &Map<String, Value>,
    kind: &str,
    value: &Value,
) -> bool {
    match kind {
        "array" => value
            .as_array()
            .is_some_and(|items| items.iter().all(Value::is_string)),
        "number" => value.as_f64().is_some_and(f64::is_finite),
        "boolean" => value.is_boolean(),
        _ => {
            let Some(text) = value.as_str() else {
                return false;
            };
            match property.get("enum").and_then(Value::as_array) {
                Some(options) => options
                    .iter()
                    .any(|option| option.as_str() == Some(text)),
                None => true,
            }
        }
    }
}

/// 丢弃声明之外的值并补齐所有声明的默认值。
pub fn normalize(
    configuration: Option<&PluginConfiguration>,
    stored: &Map<String, Value>,
) -> ConfigurationValues {
    let Some(configuration) = configuration else {
        return Map::new();
    };
    let mut next = Map::new();
    for (name, property) in &configuration.properties {
        if let Some(value) = stored.get(name) {
            if validate_property_value(property, value) {
                next.insert(name.clone(), value.clone());
                continue;
            }
        }
        if let Some(default) = &property.default {
            next.insert(name.clone(), default.clone());
        }
    }
    next
}

/// 一个插件的 `config.json` 读写句柄；不持有缓存，每次操作读取磁盘。
#[derive(Clone, Debug)]
pub struct PluginConfig {
    path: PathBuf,
    configuration: Option<PluginConfiguration>,
}

impl PluginConfig {
    pub fn new(path: PathBuf, configuration: Option<PluginConfiguration>) -> Self {
        Self {
            path,
            configuration,
        }
    }

    /// 读取配置文件并归一化；不存在或格式非法时返回默认配置。
    pub fn get(&self) -> Result<ConfigurationValues, VkxError> {
        let stored = read_values(&self.path);
        Ok(normalize(self.configuration.as_ref(), &stored))
    }

    /// 校验补丁后合并写入；未知键或类型不符立即拒绝。
    pub fn update(&self, patch: &ConfigurationValues) -> Result<ConfigurationValues, VkxError> {
        let properties = self
            .configuration
            .as_ref()
            .map(|configuration| &configuration.properties);
        for (name, value) in patch {
            let Some(property) = properties.and_then(|map| map.get(name)) else {
                return Err(VkxError::Invalid(format!(
                    "Unknown configuration key: {name}"
                )));
            };
            if !validate_property_value(property, value) {
                return Err(VkxError::Invalid(format!(
                    "Invalid configuration value for {name}"
                )));
            }
        }
        let mut merged = read_values(&self.path);
        for (name, value) in patch {
            merged.insert(name.clone(), value.clone());
        }
        let next = normalize(self.configuration.as_ref(), &merged);
        write_values(&self.path, &next)?;
        Ok(next)
    }
}

fn read_values(path: &Path) -> ConfigurationValues {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Map::new();
    };
    match serde_json::from_str::<Value>(&text) {
        Ok(Value::Object(map)) => map,
        _ => Map::new(),
    }
}

fn write_values(path: &Path, values: &ConfigurationValues) -> Result<(), VkxError> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| VkxError::Storage(error.to_string()))?;
    }
    let temporary = {
        let mut name = path
            .file_name()
            .map(|name| name.to_os_string())
            .unwrap_or_default();
        name.push(format!(".{}.tmp", std::process::id()));
        path.with_file_name(name)
    };
    let text = serde_json::to_string_pretty(values)
        .map_err(|error| VkxError::Storage(error.to_string()))?;
    std::fs::write(&temporary, text)
        .map_err(|error| VkxError::Storage(error.to_string()))?;
    std::fs::rename(&temporary, path)
        .map_err(|error| VkxError::Storage(error.to_string()))?;
    Ok(())
}

/// 把清单里的属性对象转成协议类型；调用方应先通过 [`is_configuration`]。
pub(crate) fn parse_configuration(object: &Map<String, Value>) -> Option<PluginConfiguration> {
    let title = object
        .get("title")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let mut properties = BTreeMap::new();
    for (name, raw) in object.get("properties")?.as_object()? {
        let raw = raw.as_object()?;
        let kind = match raw.get("type").and_then(Value::as_str)? {
            "string" => PropertyType::String,
            "number" => PropertyType::Number,
            "boolean" => PropertyType::Boolean,
            "array" => PropertyType::Array,
            _ => return None,
        };
        let options = match raw.get("enum") {
            Some(value) => Some(
                value
                    .as_array()?
                    .iter()
                    .map(|item| item.as_str().map(str::to_owned))
                    .collect::<Option<Vec<_>>>()?,
            ),
            None => None,
        };
        let items = raw.get("items").map(|_| ArrayItems {
            kind: ArrayItemType::String,
        });
        properties.insert(
            name.clone(),
            ConfigurationProperty {
                kind,
                default: raw.get("default").cloned(),
                options,
                description: raw
                    .get("description")
                    .and_then(Value::as_str)
                    .map(str::to_owned),
                items,
            },
        );
    }
    Some(PluginConfiguration { title, properties })
}
