// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use serde::{Deserialize, Serialize};

/// 服务端基本信息（对应 `GET /api/info`）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerInfo {
    #[serde(default = "default_name")]
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub pid: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hostname: Option<String>,
    #[serde(default)]
    pub urls: Vec<String>,
    #[serde(default)]
    pub paths: ServerPaths,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capabilities: Option<ServerCapabilities>,
}

impl Default for ServerInfo {
    fn default() -> Self {
        Self {
            name: default_name(),
            version: String::new(),
            pid: 0,
            hostname: None,
            urls: Vec::new(),
            paths: ServerPaths::default(),
            capabilities: None,
        }
    }
}

fn default_name() -> String {
    "vulkara".to_owned()
}

/// 服务端本地路径（对应 TS `ServerInfo.paths`）。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerPaths {
    pub tmp: String,
}

/// 服务端可选能力（对应 TS `ServerInfo.capabilities`）。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerCapabilities {
    #[serde(
        rename = "persistentPty",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub persistent_pty: Option<bool>,
}

/// 一次性配对码（对应 `POST /api/pair`）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairingCode {
    pub code: String,
    /// 有效期（秒）。
    pub expires_in: u64,
}

/// 兑换配对码得到的会话 token（对应 `GET /auth/connect/:code`）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairingSession {
    pub token: String,
}
