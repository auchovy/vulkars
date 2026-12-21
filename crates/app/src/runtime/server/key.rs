// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use std::fmt;

use serde::{Deserialize, Serialize};

/// 服务器连接键：HTTP 连接使用规范 URL，sidecar 固定为 `sidecar`，
/// 插件服务器使用 `plugin:id`。
#[derive(
    Clone,
    Debug,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Serialize,
    Deserialize,
)]
pub struct ServerKey(String);

impl ServerKey {
    /// 由任意字符串构造连接键。
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    /// 取得键的文本形式。
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// 取出拥有的键字符串。
    pub fn into_string(self) -> String {
        self.0
    }
}

impl fmt::Display for ServerKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<&str> for ServerKey {
    fn from(value: &str) -> Self {
        Self::new(value)
    }
}

impl From<String> for ServerKey {
    fn from(value: String) -> Self {
        Self(value)
    }
}
