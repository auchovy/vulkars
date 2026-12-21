// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 服务器连接模型、健康状态排序、替换管理与列表行/菜单视图
//! （对应 `runtime/server/registry.tsx`、`runtime/server/health-machine.ts`
//! 和 `servers/registry/*`）。

use std::collections::{HashMap, HashSet};

use gpui::Div;

use ui::theme::Theme;

// ---------------------------------------------------------------------------
// 地址解析
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedUrl {
    pub scheme: String,
    pub host: String,
    pub port: Option<String>,
    pub username: String,
    pub password: String,
    pub path: String,
    pub query: Option<String>,
    pub fragment: Option<String>,
}

impl ParsedUrl {
    /// URL 的 origin：默认端口会被省略，主机名保持标准形式。
    pub fn origin(&self) -> String {
        let port = match &self.port {
            Some(port) if !is_default_port(&self.scheme, port) => format!(":{port}"),
            _ => String::new(),
        };

        format!("{}://{}{}", self.scheme, self.host, port)
    }

    pub fn hostname(&self) -> &str {
        &self.host
    }

    pub fn query_is(&self, key: &str) -> bool {
        self.query.as_deref().is_some_and(|query| {
            query.split('&').any(|part| {
                let name = part.split('=').next().unwrap_or_default();

                name == key
            })
        })
    }
}

fn is_default_port(scheme: &str, port: &str) -> bool {
    (scheme == "http" && port == "80") || (scheme == "https" && port == "443")
}

fn scheme_valid(scheme: &str) -> bool {
    let mut chars = scheme.chars();

    match chars.next() {
        Some(first) if first.is_ascii_alphabetic() => {
            chars.all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '+' | '-' | '.'))
        }
        _ => false,
    }
}

fn validate_port(port: &str) -> Option<String> {
    if port.is_empty() || !port.chars().all(|ch| ch.is_ascii_digit()) {
        return None;
    }

    let value = port.parse::<u32>().ok()?;

    if value > 65_535 {
        return None;
    }

    Some(value.to_string())
}

fn parse_host_port(input: &str) -> Option<(String, Option<String>)> {
    if input.is_empty() {
        return None;
    }

    if input.starts_with('[') {
        let close = input.find(']')?;
        let host = &input[..=close];

        if host.len() <= 2 {
            return None;
        }

        let rest = &input[close + 1..];
        let port = if let Some(port) = rest.strip_prefix(':') {
            Some(validate_port(port)?)
        } else if rest.is_empty() {
            None
        } else {
            return None;
        };

        return Some((host.to_ascii_lowercase(), port));
    }

    let (host, port) = match input.rsplit_once(':') {
        Some((host, port)) if !host.contains(':') => {
            let port = if port.is_empty() {
                None
            } else {
                Some(validate_port(port)?)
            };

            (host, port)
        }
        Some(_) => return None,
        None => (input, None),
    };

    if host.is_empty()
        || host
            .chars()
            .any(|ch| ch.is_whitespace() || ch.is_control() || matches!(ch, '/' | '\\' | '?' | '#'))
    {
        return None;
    }

    Some((host.to_ascii_lowercase(), port))
}

/// 足够覆盖 HTTP(S) 服务器地址校验的 URL 解析器，不引入额外依赖。
pub fn parse_url(input: &str) -> Option<ParsedUrl> {
    let trimmed = input.trim();

    if trimmed.is_empty() {
        return None;
    }

    let (scheme, rest) = trimmed.split_once("://")?;

    if !scheme_valid(scheme) {
        return None;
    }

    let authority_end = rest
        .find(|ch: char| matches!(ch, '/' | '?' | '#'))
        .unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    let remainder = &rest[authority_end..];
    let (userinfo, hostport) = match authority.rsplit_once('@') {
        Some((userinfo, hostport)) => (Some(userinfo), hostport),
        None => (None, authority),
    };
    let (username, password) = match userinfo {
        Some(info) => match info.split_once(':') {
            Some((username, password)) => (username.to_string(), password.to_string()),
            None => (info.to_string(), String::new()),
        },
        None => (String::new(), String::new()),
    };
    let (host, port) = parse_host_port(hostport)?;
    let (before_hash, fragment) = match remainder.split_once('#') {
        Some((before, fragment)) => (before, Some(fragment.to_string())),
        None => (remainder, None),
    };
    let (before_query, query) = match before_hash.split_once('?') {
        Some((before, query)) => (before, Some(query.to_string())),
        None => (before_hash, None),
    };
    let path = if before_query.is_empty() {
        "/".to_string()
    } else {
        before_query.to_string()
    };

    Some(ParsedUrl {
        scheme: scheme.to_ascii_lowercase(),
        host,
        port,
        username,
        password,
        path,
        query,
        fragment,
    })
}

/// 与 `runtime/server/registry.tsx` 的 `normalizeServerUrl` 一致。
pub fn normalize_server_url(input: &str) -> Option<String> {
    let trimmed = input.trim();

    if trimmed.is_empty() {
        return None;
    }

    let with_protocol = if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_string()
    } else {
        format!("http://{trimmed}")
    };

    Some(with_protocol.trim_end_matches('/').to_string())
}

/// 合法的服务器地址（对应 `servers/connect/pairing.ts` 的 `serverAddress`）。
pub fn server_address(value: &str) -> Option<String> {
    let trimmed = value.trim();

    if value.contains("://")
        && !(trimmed.starts_with("http://") || trimmed.starts_with("https://"))
    {
        return None;
    }

    let normalized = normalize_server_url(value)?;
    let url = parse_url(&normalized)?;

    if url.scheme != "http" && url.scheme != "https" {
        return None;
    }

    if !url.username.is_empty() || !url.password.is_empty() {
        return None;
    }

    if url.query.as_deref().is_some_and(|query| !query.is_empty())
        || url.fragment.as_deref().is_some_and(|fragment| !fragment.is_empty())
    {
        return None;
    }

    Some(normalized)
}

// ---------------------------------------------------------------------------
// 连接模型
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerHttpBase {
    pub url: String,
    pub password: Option<String>,
}

impl ServerHttpBase {
    pub fn new(url: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            password: None,
        }
    }

    pub fn with_password(mut self, password: impl Into<String>) -> Self {
        self.password = Some(password.into());
        self
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerHttp {
    pub display_name: Option<String>,
    pub label: Option<String>,
    pub http: ServerHttpBase,
}

impl ServerHttp {
    pub fn new(http: ServerHttpBase) -> Self {
        Self {
            display_name: None,
            label: None,
            http,
        }
    }

    pub fn with_display_name(mut self, display_name: Option<String>) -> Self {
        self.display_name = display_name;
        self
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sidecar {
    pub variant: String,
    pub display_name: Option<String>,
    pub label: Option<String>,
    pub http: ServerHttpBase,
}

impl Sidecar {
    pub fn base(http: ServerHttpBase) -> Self {
        Self {
            variant: "base".to_string(),
            display_name: None,
            label: None,
            http,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PluginServerStatus {
    Ready { http: ServerHttpBase },
    Starting,
    Failed { message: String },
    Stopped,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginServer {
    pub key: String,
    pub plugin: String,
    pub status: PluginServerStatus,
    pub managed: bool,
    pub display_name: Option<String>,
    pub label: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ServerConnection {
    Http(ServerHttp),
    Sidecar(Sidecar),
    Plugin(PluginServer),
}

impl ServerConnection {
    pub fn http_server(url: impl Into<String>) -> Self {
        Self::Http(ServerHttp::new(ServerHttpBase::new(url)))
    }

    pub fn key(&self) -> String {
        match self {
            Self::Http(http) => http.http.url.clone(),
            Self::Sidecar(_) => "sidecar".to_string(),
            Self::Plugin(plugin) => plugin.key.clone(),
        }
    }

    /// 桌面端内置的本地 sidecar。
    pub fn builtin(&self) -> bool {
        matches!(self, Self::Sidecar(sidecar) if sidecar.variant == "base")
    }

    pub fn is_http(&self) -> bool {
        matches!(self, Self::Http(_))
    }

    pub fn display_name(&self) -> Option<&str> {
        match self {
            Self::Http(http) => http.display_name.as_deref(),
            Self::Sidecar(sidecar) => sidecar.display_name.as_deref(),
            Self::Plugin(plugin) => plugin.display_name.as_deref(),
        }
    }

    /// 探活、展示和调用使用的端点；插件服务器未就绪时没有端点。
    pub fn http(&self) -> Option<&ServerHttpBase> {
        match self {
            Self::Http(http) => Some(&http.http),
            Self::Sidecar(sidecar) => Some(&sidecar.http),
            Self::Plugin(plugin) => match &plugin.status {
                PluginServerStatus::Ready { http } => Some(http),
                _ => None,
            },
        }
    }

    /// 桌面端 sidecar，或与网页自身同源的 loopback HTTP 连接。
    pub fn local(&self, own_url: Option<&str>) -> bool {
        if self.builtin() {
            return true;
        }

        let Self::Http(http) = self else {
            return false;
        };
        let Some(own_url) = own_url else {
            return false;
        };

        match (loopback_origin(&http.http.url), loopback_origin(own_url)) {
            (Some(left), Some(right)) => left == right,
            _ => false,
        }
    }
}

fn loopback_origin(url: &str) -> Option<String> {
    let parsed = parse_url(url)?;

    if !matches!(
        parsed.host.as_str(),
        "localhost" | "127.0.0.1" | "[::1]"
    ) {
        return None;
    }

    let port = parsed.port.unwrap_or_else(|| {
        if parsed.scheme == "https" {
            "443".to_string()
        } else {
            "80".to_string()
        }
    });

    Some(format!("{}://127.0.0.1:{}", parsed.scheme, port))
}

/// 服务器名称：优先自定义显示名，否则去掉协议与尾斜杠的地址。
pub fn server_name(conn: Option<&ServerConnection>, ignore_display_name: bool) -> String {
    let Some(conn) = conn else {
        return String::new();
    };

    if !ignore_display_name {
        if let Some(name) = conn.display_name().filter(|name| !name.is_empty()) {
            return name.to_string();
        }
    }

    let url = conn.http().map(|http| http.url.as_str()).unwrap_or_default();
    let without_scheme = url
        .strip_prefix("http://")
        .or_else(|| url.strip_prefix("https://"))
        .unwrap_or(url);

    without_scheme.trim_end_matches('/').to_string()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CurrentServerInfo<'a> {
    pub hostname: Option<&'a str>,
    pub fallback: &'a str,
}

/// 切换器与标题显示的名称：自定义名优先；当前服务器退回到主机名或回退文案。
pub fn server_label(
    conn: Option<&ServerConnection>,
    current: Option<CurrentServerInfo<'_>>,
) -> String {
    let Some(conn) = conn else {
        return String::new();
    };

    if let Some(name) = conn.display_name().filter(|name| !name.is_empty()) {
        return name.to_string();
    }

    if let Some(current) = current {
        return current
            .hostname
            .filter(|hostname| !hostname.is_empty())
            .unwrap_or(current.fallback)
            .to_string();
    }

    server_name(Some(conn), false)
}

// ---------------------------------------------------------------------------
// 健康状态与排序
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ServerHealth {
    Healthy {
        version: Option<String>,
        hostname: Option<String>,
    },
    Unauthorized,
    Unreachable,
    Checking { managed: bool },
    Incompatible,
    Starting,
    Auth,
    Stopped,
}

pub fn is_server_failed(health: Option<&ServerHealth>) -> bool {
    matches!(
        health,
        Some(
            ServerHealth::Unreachable
                | ServerHealth::Unauthorized
                | ServerHealth::Incompatible
        )
    )
}

pub fn is_server_unauthorized(health: Option<&ServerHealth>) -> bool {
    matches!(health, Some(ServerHealth::Unauthorized))
}

/// 健康排序：健康 0，失败 2，其余（含未知、检查中）1。
pub fn select_server_health_rank(health: Option<&ServerHealth>) -> u8 {
    if matches!(health, Some(ServerHealth::Healthy { .. })) {
        return 0;
    }

    if is_server_failed(health) {
        return 2;
    }

    1
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServerIndicator {
    Healthy,
    Unreachable,
    Auth,
    Connecting,
    Incompatible,
    Unknown,
}

impl ServerIndicator {
    pub fn label(self) -> &'static str {
        match self {
            Self::Healthy => "已连接",
            Self::Unreachable => "无法连接",
            Self::Auth => "需要身份验证",
            Self::Connecting => "正在连接",
            Self::Incompatible => "版本不兼容",
            Self::Unknown => "未知状态",
        }
    }
}

pub fn select_server_indicator(health: Option<&ServerHealth>) -> ServerIndicator {
    match health {
        None | Some(ServerHealth::Stopped) => ServerIndicator::Unknown,
        Some(ServerHealth::Auth | ServerHealth::Unauthorized) => ServerIndicator::Auth,
        Some(ServerHealth::Starting) => ServerIndicator::Connecting,
        Some(ServerHealth::Checking { managed }) => {
            if *managed {
                ServerIndicator::Connecting
            } else {
                ServerIndicator::Unknown
            }
        }
        Some(ServerHealth::Healthy { .. }) => ServerIndicator::Healthy,
        Some(ServerHealth::Unreachable) => ServerIndicator::Unreachable,
        Some(ServerHealth::Incompatible) => ServerIndicator::Incompatible,
    }
}

/// 按健康等级稳定排序，同等级保持原顺序。
pub fn sort_server_connections(
    servers: &[ServerConnection],
    health: &HashMap<String, ServerHealth>,
) -> Vec<ServerConnection> {
    let mut indexed = servers
        .iter()
        .enumerate()
        .map(|(index, server)| {
            let rank = select_server_health_rank(health.get(&server.key()));

            (index, rank, server)
        })
        .collect::<Vec<_>>();

    indexed.sort_by(|left, right| left.1.cmp(&right.1).then(left.0.cmp(&right.0)));
    indexed.into_iter().map(|(_, _, server)| server.clone()).collect()
}

// ---------------------------------------------------------------------------
// 替换与注册表管理
// ---------------------------------------------------------------------------

/// 先移除旧服务器的标签页，添加新服务器成功后再移除旧服务器。
pub fn replace_server_connection(
    original_key: &str,
    next: ServerHttp,
    remove_tabs: impl FnOnce(&str),
    add: impl FnOnce(ServerHttp) -> Option<ServerConnection>,
    remove: impl FnOnce(&str),
) -> Option<ServerConnection> {
    remove_tabs(original_key);
    let added = add(next)?;
    remove(original_key);
    Some(added)
}

/// 持久化与插件贡献的服务器集合（简化版 `useServers`）。
#[derive(Clone, Debug, Default)]
pub struct ServerRegistry {
    stored: Vec<ServerHttp>,
    provided: Vec<ServerConnection>,
    hidden: HashSet<String>,
    hostnames: HashMap<String, String>,
    canonical_local_server: Option<String>,
}

impl ServerRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_provided(mut self, provided: Vec<ServerConnection>) -> Self {
        self.provided = provided;
        self
    }

    pub fn set_canonical_local_server(&mut self, key: Option<String>) {
        self.canonical_local_server = key;
    }

    /// 合并插件贡献与已保存服务器；同 key 时已保存项覆盖。
    pub fn list(&self) -> Vec<ServerConnection> {
        let mut merged: Vec<ServerConnection> = Vec::new();

        for conn in self
            .provided
            .iter()
            .cloned()
            .chain(self.stored.iter().cloned().map(ServerConnection::Http))
        {
            let key = conn.key();

            if let Some(existing) = merged.iter_mut().find(|item| item.key() == key) {
                *existing = conn;
            } else {
                merged.push(conn);
            }
        }

        merged
    }

    pub fn visible(&self) -> Vec<ServerConnection> {
        let all = self.list();
        let visible = all
            .iter()
            .filter(|conn| !self.hidden.contains(&conn.key()))
            .cloned()
            .collect::<Vec<_>>();

        if !visible.is_empty() || all.is_empty() {
            return visible;
        }

        let fallback = all
            .iter()
            .find(|conn| conn.builtin())
            .cloned()
            .unwrap_or_else(|| all[0].clone());

        vec![fallback]
    }

    pub fn sorted(&self, health: &HashMap<String, ServerHealth>) -> Vec<ServerConnection> {
        sort_server_connections(&self.list(), health)
    }

    pub fn add(&mut self, input: ServerHttp) -> Option<ServerConnection> {
        let url = normalize_server_url(&input.http.url)?;
        let mut conn = input;

        conn.http.url = url.clone();

        if let Some(existing) = self.stored.iter_mut().find(|item| item.http.url == url) {
            *existing = conn.clone();
        } else {
            self.stored.push(conn.clone());
        }

        Some(ServerConnection::Http(conn))
    }

    pub fn remove(&mut self, key: &str) {
        self.stored.retain(|item| item.http.url != key);
        self.unhide_shown();
    }

    /// 清除因“至少显示一台”回退规则而仍然显示的服务器隐藏标记。
    fn unhide_shown(&mut self) {
        for conn in self.visible() {
            self.hidden.remove(&conn.key());
        }
    }

    pub fn replace(
        &mut self,
        original_key: &str,
        next: ServerHttp,
    ) -> Option<ServerConnection> {
        let original_key = original_key.to_string();
        let added = self.add(next)?;

        self.remove(&original_key);
        Some(added)
    }

    pub fn can_remove(&self, key: &str) -> bool {
        if self
            .provided
            .iter()
            .any(|server| server.key() == key)
        {
            return false;
        }

        self.stored.iter().any(|server| server.http.url == key)
    }

    pub fn is_hidden(&self, key: &str) -> bool {
        self.hidden.contains(key)
            && !self.visible().iter().any(|conn| conn.key() == key)
    }

    pub fn set_hidden(&mut self, key: &str, hidden: bool) {
        if hidden
            && self
                .visible()
                .iter()
                .all(|conn| conn.key() == key)
        {
            return;
        }

        if hidden {
            self.hidden.insert(key.to_string());
        } else {
            self.hidden.remove(key);
        }
    }

    pub fn can_hide(&self, key: &str) -> bool {
        let visible = self.visible();
        let conn = self.list().into_iter().find(|conn| conn.key() == key);

        visible.len() > 1 && conn.is_some_and(|conn| conn.builtin())
    }

    pub fn set_hostname(&mut self, key: &str, hostname: &str) {
        self.hostnames.insert(key.to_string(), hostname.to_string());
    }

    pub fn label(&self, conn: &ServerConnection, current_fallback: &str) -> String {
        let key = conn.key();
        let current = conn.builtin()
            || self.canonical_local_server.as_deref() == Some(key.as_str());

        let info = current.then(|| CurrentServerInfo {
            hostname: self.hostnames.get(&key).map(String::as_str),
            fallback: current_fallback,
        });

        server_label(Some(conn), info)
    }

    pub fn demo() -> Self {
        let mut registry = Self::new().with_provided(vec![ServerConnection::Sidecar(
            Sidecar::base(ServerHttpBase::new("http://127.0.0.1:4096")),
        )]);

        registry.add(ServerHttp::new(ServerHttpBase::new("http://192.168.1.2:4096")));
        registry.add(ServerHttp::new(ServerHttpBase::new(
            "https://remote.example.com",
        )));
        registry
    }
}

// ---------------------------------------------------------------------------
// 视图投影
// ---------------------------------------------------------------------------

impl ServerIndicator {
    fn view(self) -> ui::servers::registry::HealthIndicator {
        use ui::servers::registry::HealthIndicator;

        match self {
            Self::Healthy => HealthIndicator::Healthy,
            Self::Unreachable => HealthIndicator::Unreachable,
            Self::Auth => HealthIndicator::Auth,
            Self::Connecting => HealthIndicator::Connecting,
            Self::Incompatible => HealthIndicator::Incompatible,
            Self::Unknown => HealthIndicator::Unknown,
        }
    }
}

pub fn server_health_indicator(theme: &Theme, health: Option<&ServerHealth>) -> Div {
    ui::servers::registry::health_indicator(theme, select_server_indicator(health).view())
}

pub fn server_label_view(theme: &Theme, name: &str, hint: Option<&str>) -> Div {
    ui::servers::registry::server_label(theme, name, hint)
}

pub struct ServerRowView<'a> {
    pub theme: &'a Theme,
    pub server: &'a ServerConnection,
    pub health: Option<&'a ServerHealth>,
    pub label: &'a str,
    pub hint: Option<&'a str>,
    pub selected: bool,
    pub hidden: bool,
}

/// 服务器列表中的一行：健康指示、名称、地址与隐藏标记。
pub fn server_row_view(props: ServerRowView<'_>) -> Div {
    let url = props
        .server
        .http()
        .map(|http| http.url.as_str())
        .unwrap_or_default();
    let indicator = select_server_indicator(props.health);
    let status =
        (!props.hidden && indicator != ServerIndicator::Healthy).then(|| indicator.label());

    ui::servers::registry::server_row(
        props.theme,
        &ui::servers::registry::ServerRowView {
            label: props.label,
            hint: props.hint,
            url,
            selected: props.selected,
            hidden: props.hidden,
            indicator: indicator.view(),
            status,
        },
    )
}

pub struct ServerRowMenuProps<'a> {
    pub theme: &'a Theme,
    pub builtin: bool,
    pub is_http: bool,
    pub can_remove: bool,
    pub can_hide: bool,
    pub hidden: bool,
}

/// 行尾的更多操作菜单视图（编辑、显示/隐藏、移除）。
pub fn server_row_menu_view(props: ServerRowMenuProps<'_>) -> Div {
    ui::servers::registry::server_row_menu(
        props.theme,
        &ui::servers::registry::ServerRowMenuView {
            edit_enabled: !props.builtin && props.is_http,
            hidden: props.hidden,
            can_hide: props.can_hide,
            can_remove: props.can_remove,
        },
    )
}

/// “添加服务器”按钮视图；有插件贡献项时显示为菜单。
pub fn add_server_menu_view(theme: &Theme, extra_items: &[String], compact: bool) -> Div {
    ui::servers::registry::add_server_menu(theme, extra_items, compact)
}

/// 插件贡献的服务器行内容（无插件时为普通行）。
pub fn plugin_server_row_view(
    theme: &Theme,
    name: &str,
    health: Option<&ServerHealth>,
) -> Div {
    ui::servers::registry::plugin_server_row(theme, name, select_server_indicator(health).view())
}
