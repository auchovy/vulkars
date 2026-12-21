// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::health::ServerHealthInput;
use super::key::ServerKey;

/// HTTP 基础端点：URL 与可选的 Basic 密码。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerHttpBase {
    /// 服务根地址，末尾不含 `/`。
    pub url: String,
    /// HTTP Basic 密码；用户名恒为 `opencode`。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
}

impl ServerHttpBase {
    /// 构造一个不带密码的端点。
    pub fn new(url: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            password: None,
        }
    }

    /// 构造一个带密码的端点。
    pub fn with_password(
        url: impl Into<String>,
        password: Option<String>,
    ) -> Self {
        Self {
            url: url.into(),
            password,
        }
    }
}

/// 插件贡献的服务器所报告的阶段；`ready` 时携带端点。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum PluginServerStatus {
    /// 尚未运行。
    Stopped,
    /// 正在启动。
    Starting,
    /// 等待用户登录。
    Auth,
    /// 启动失败。
    Failed,
    /// 与本客户端不兼容。
    Incompatible,
    /// 已就绪，可以进行探测与调用。
    Ready {
        /// 该服务器提供的端点。
        http: ServerHttpBase,
    },
}

/// 插件服务器被宿主记录的阶段，不含 `ready`。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PluginStage {
    /// 尚未运行。
    Stopped,
    /// 正在启动。
    Starting,
    /// 等待登录。
    Auth,
    /// 启动失败。
    Failed,
    /// 版本不兼容。
    Incompatible,
}

impl PluginServerStatus {
    /// 不是 `ready` 时返回对应的阶段。
    pub fn stage(&self) -> Option<PluginStage> {
        match self {
            Self::Stopped => Some(PluginStage::Stopped),
            Self::Starting => Some(PluginStage::Starting),
            Self::Auth => Some(PluginStage::Auth),
            Self::Failed => Some(PluginStage::Failed),
            Self::Incompatible => Some(PluginStage::Incompatible),
            Self::Ready { .. } => None,
        }
    }
}

/// 应用列表中的一个服务器连接。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum ServerConnection {
    /// 普通 HTTP(S) 服务器。
    Http {
        /// 端点信息。
        http: ServerHttpBase,
        /// 启动参数提供的令牌覆盖了持久化凭据。
        #[serde(
            default,
            rename = "authToken",
            skip_serializing_if = "Option::is_none"
        )]
        auth_token: Option<bool>,
        /// 用户自定义显示名。
        #[serde(
            default,
            rename = "displayName",
            skip_serializing_if = "Option::is_none"
        )]
        display_name: Option<String>,
        /// 列表中的标签。
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
    },
    /// 桌面端随应用启动的 sidecar。
    Sidecar {
        /// 变体名，内置服务器为 `base`。
        variant: String,
        /// 端点信息。
        http: ServerHttpBase,
        /// 用户自定义显示名。
        #[serde(
            default,
            rename = "displayName",
            skip_serializing_if = "Option::is_none"
        )]
        display_name: Option<String>,
        /// 列表中的标签。
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
    },
    /// GUI 插件贡献的服务器，例如 SSH 或 WSL。
    Plugin {
        /// 连接键，形如 `plugin:id`。
        key: String,
        /// 所属插件 ID。
        plugin: String,
        /// 插件报告的状态。
        status: PluginServerStatus,
        /// 端点由插件重新解析（例如隧道），连接可能断开再恢复。
        managed: bool,
        /// 用户自定义显示名。
        #[serde(
            default,
            rename = "displayName",
            skip_serializing_if = "Option::is_none"
        )]
        display_name: Option<String>,
        /// 列表中的标签。
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
    },
}

impl ServerConnection {
    /// 服务器连接键。
    pub fn key(&self) -> ServerKey {
        match self {
            Self::Http { http, .. } => ServerKey::new(http.url.as_str()),
            Self::Sidecar { .. } => ServerKey::new("sidecar"),
            Self::Plugin { key, .. } => ServerKey::new(key.as_str()),
        }
    }

    /// 可探测或调用的端点；插件服务器尚未就绪时为 `None`。
    pub fn http(&self) -> Option<&ServerHttpBase> {
        match self {
            Self::Http { http, .. } | Self::Sidecar { http, .. } => Some(http),
            Self::Plugin { status, .. } => match status {
                PluginServerStatus::Ready { http } => Some(http),
                _ => None,
            },
        }
    }

    /// 用户自定义显示名。
    pub fn display_name(&self) -> Option<&str> {
        match self {
            Self::Http { display_name, .. }
            | Self::Sidecar { display_name, .. }
            | Self::Plugin { display_name, .. } => display_name.as_deref(),
        }
    }

    /// 转为健康检查输入，对应 TS `healthInput`。
    pub fn health_input(&self) -> ServerHealthInput {
        let key = self.key();
        match self {
            Self::Plugin {
                status, managed, ..
            } => match status {
                PluginServerStatus::Ready { http } => {
                    ServerHealthInput::Endpoint {
                        key,
                        http: http.clone(),
                        managed: *managed,
                    }
                }
                other => match other.stage() {
                    Some(stage) => ServerHealthInput::Staged { key, stage },
                    None => ServerHealthInput::Staged {
                        key,
                        stage: PluginStage::Failed,
                    },
                },
            },
            _ => match self.http() {
                Some(http) => ServerHealthInput::Endpoint {
                    key,
                    http: http.clone(),
                    managed: false,
                },
                None => ServerHealthInput::Staged {
                    key,
                    stage: PluginStage::Failed,
                },
            },
        }
    }
}

/// 规范化用户输入的服务器地址。
///
/// 去掉首尾空白；缺少协议时补 `http://`；末尾的 `/` 全部去掉。
/// 空输入返回 `None`。
pub fn normalize_server_url(input: &str) -> Option<String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return None;
    }
    let with_protocol = if trimmed.starts_with("http://")
        || trimmed.starts_with("https://")
    {
        trimmed.to_owned()
    } else {
        format!("http://{trimmed}")
    };
    Some(with_protocol.trim_end_matches('/').to_owned())
}

/// 从 URL 中取出去掉协议与末尾斜杠的显示地址。
fn display_url_name(url: &str) -> String {
    let without_scheme = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .unwrap_or(url);
    without_scheme.trim_end_matches('/').to_owned()
}

/// 服务器列表中的名称。
pub fn server_name(
    conn: Option<&ServerConnection>,
    ignore_display_name: bool,
) -> String {
    let Some(conn) = conn else {
        return String::new();
    };
    if !ignore_display_name {
        if let Some(name) = conn.display_name() {
            if !name.is_empty() {
                return name.to_owned();
            }
        }
    }
    conn.http()
        .map(|http| display_url_name(&http.url))
        .unwrap_or_default()
}

/// 当前服务器名称的回退信息。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerLabelCurrent {
    /// 服务器上次健康检查报告的主机名。
    pub hostname: Option<String>,
    /// 主机名缺失时显示的回退名，例如“本机”。
    pub fallback: String,
}

/// 切换器与标题使用的服务器名称。
///
/// 自定义显示名优先；当前服务器使用主机名或回退名；其余服务器显示地址。
pub fn server_label(
    conn: &ServerConnection,
    current: Option<&ServerLabelCurrent>,
) -> String {
    if let Some(name) = conn.display_name() {
        if !name.is_empty() {
            return name.to_owned();
        }
    }
    if let Some(current) = current {
        return match current.hostname.as_deref() {
            Some(hostname) if !hostname.is_empty() => hostname.to_owned(),
            _ => current.fallback.clone(),
        };
    }
    server_name(Some(conn), false)
}

/// 是否为内置 sidecar 服务器（`sidecar` 的 `base` 变体）。
pub fn builtin(conn: &ServerConnection) -> bool {
    matches!(
        conn,
        ServerConnection::Sidecar { variant, .. } if variant == "base"
    )
}

/// 解析 URL 的协议、主机与端口，用于回环来源比较。
fn parse_url_origin(url: &str) -> Option<(String, String, String)> {
    let (scheme, rest) = url.split_once("://")?;
    if scheme.is_empty() {
        return None;
    }
    let scheme = scheme.to_ascii_lowercase();
    let authority_end = rest
        .find(|ch| matches!(ch, '/' | '?' | '#'))
        .unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    if authority.is_empty() {
        return None;
    }
    // 去掉 userinfo，只保留主机与端口。
    let host_port = authority
        .rsplit_once('@')
        .map(|(_, host)| host)
        .unwrap_or(authority);
    if host_port.is_empty() {
        return None;
    }
    if let Some(stripped) = host_port.strip_prefix('[') {
        let (host, after) = stripped.split_once(']')?;
        let port = after.strip_prefix(':').unwrap_or("");
        if !port.is_empty() && port.parse::<u16>().is_err() {
            return None;
        }
        return Some((
            scheme,
            format!("[{host}]").to_ascii_lowercase(),
            port.to_owned(),
        ));
    }
    let (host, port) = match host_port.rsplit_once(':') {
        Some((host, port)) => (host, port),
        None => (host_port, ""),
    };
    if host.is_empty() {
        return None;
    }
    if !port.is_empty() && port.parse::<u16>().is_err() {
        return None;
    }
    if host.contains(char::is_whitespace) {
        return None;
    }
    Some((scheme, host.to_ascii_lowercase(), port.to_owned()))
}

/// 回环地址的规范来源；非回环或无法解析时返回 `None`。
///
/// 对应 TS `loopbackOrigin`：`localhost`、`127.0.0.1`、`[::1]` 统一成
/// `协议://127.0.0.1:端口`，缺省端口按协议取 80/443。
pub fn loopback_origin(url: &str) -> Option<String> {
    let (scheme, host, port) = parse_url_origin(url)?;
    if !matches!(host.as_str(), "localhost" | "127.0.0.1" | "[::1]") {
        return None;
    }
    let port = if port.is_empty() {
        if scheme == "https" {
            "443".to_owned()
        } else {
            "80".to_owned()
        }
    } else {
        port
    };
    Some(format!("{scheme}://127.0.0.1:{port}"))
}

/// 该服务器是否就是本机侧服务器。
///
/// 内置 sidecar 总是本地；HTTP 连接需与 `own_url` 指向同一回环来源。
/// 其他回环端口可能属于 WSL 服务器、隧道或容器，不算本地。
pub fn local(
    conn: Option<&ServerConnection>,
    own_url: Option<&str>,
) -> bool {
    let Some(conn) = conn else {
        return false;
    };
    if builtin(conn) {
        return true;
    }
    let ServerConnection::Http { http, .. } = conn else {
        return false;
    };
    let Some(own_url) = own_url else {
        return false;
    };
    match (loopback_origin(&http.url), loopback_origin(own_url)) {
        (Some(origin), Some(own)) => origin == own,
        _ => false,
    }
}

/// 合并两个同键 HTTP 连接的字段：`incoming` 的已设置字段覆盖 `existing`。
fn merge_connection(
    existing: &ServerConnection,
    incoming: &ServerConnection,
) -> ServerConnection {
    match (existing, incoming) {
        (
            ServerConnection::Http {
                http: old_http,
                auth_token: old_auth,
                display_name: old_display,
                label: old_label,
            },
            ServerConnection::Http {
                http: new_http,
                auth_token: new_auth,
                display_name: new_display,
                label: new_label,
            },
        ) => ServerConnection::Http {
            http: ServerHttpBase {
                url: new_http.url.clone(),
                password: new_http
                    .password
                    .clone()
                    .or_else(|| old_http.password.clone()),
            },
            auth_token: new_auth.or(*old_auth),
            display_name: new_display
                .clone()
                .or_else(|| old_display.clone()),
            label: new_label.clone().or_else(|| old_label.clone()),
        },
        _ => incoming.clone(),
    }
}

/// 合并启动参数提供的服务器与持久化列表，对应 TS `resolveServerList`。
///
/// 启动参数中的同 URL 服务器覆盖持久化项；未显式给出的密码等字段保留。
pub fn resolve_server_list(
    provided: &[ServerConnection],
    stored: &[ServerConnection],
) -> Vec<ServerConnection> {
    let mut merged: Vec<(ServerKey, ServerConnection)> = Vec::new();
    for conn in provided {
        let key = conn.key();
        if let Some((_, slot)) = merged.iter_mut().find(|(k, _)| *k == key) {
            *slot = conn.clone();
        } else {
            merged.push((key, conn.clone()));
        }
    }
    for conn in stored {
        let key = conn.key();
        if let Some((_, slot)) = merged.iter_mut().find(|(k, _)| *k == key) {
            *slot = merge_connection(slot, conn);
        } else {
            merged.push((key, conn.clone()));
        }
    }
    merged.into_iter().map(|(_, conn)| conn).collect()
}

/// 是否可以移除一个服务器。
///
/// 启动参数提供的服务器不可移除；只有持久化列表中存在该键时才能移除。
pub fn can_remove_server(
    key: &ServerKey,
    provided: &[ServerConnection],
    stored: &[ServerConnection],
) -> bool {
    if provided.iter().any(|conn| conn.key() == *key) {
        return false;
    }
    stored.iter().any(|conn| match conn {
        ServerConnection::Http { http, .. } => http.url == key.as_str(),
        _ => false,
    })
}

/// 首页与切换器可见的服务器，对应 TS `resolveVisibleServers`。
///
/// 全部被隐藏时仍至少显示一个：优先内置服务器，否则第一个。
pub fn resolve_visible_servers(
    servers: &[ServerConnection],
    hidden: &BTreeMap<String, bool>,
) -> Vec<ServerConnection> {
    let visible: Vec<ServerConnection> = servers
        .iter()
        .filter(|conn| {
            !hidden
                .get(conn.key().as_str())
                .copied()
                .unwrap_or(false)
        })
        .cloned()
        .collect();
    if !visible.is_empty() || servers.is_empty() {
        return visible;
    }
    let fallback = servers
        .iter()
        .find(|conn| builtin(conn))
        .unwrap_or(&servers[0]);
    vec![fallback.clone()]
}
