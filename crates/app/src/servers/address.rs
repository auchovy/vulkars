// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 服务器地址解析与连接模型：连接页输入校验、配对链接解析共用。
//!
//! 这里只处理地址语法与 `http`/`https` 连接结构，运行期连接模型与
//! 服务器注册表在 [`crate::runtime::server`]。

use crate::runtime::normalize_server_url;

/// 足够覆盖 HTTP(S) 服务器地址校验的 URL 分解结果。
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

/// 解析 HTTP(S) 服务器地址；不引入额外依赖。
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

/// 合法的服务器地址（对应 `servers/connect/pairing.ts` 的 `serverAddress`）。
pub fn server_address(value: &str) -> Option<String> {
    let trimmed = value.trim();

    if value.contains("://") && !(trimmed.starts_with("http://") || trimmed.starts_with("https://"))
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
        || url
            .fragment
            .as_deref()
            .is_some_and(|fragment| !fragment.is_empty())
    {
        return None;
    }

    Some(normalized)
}

/// 连接页构造和保存的 HTTP 端点：地址与可选的 Basic 密码。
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

/// 连接页保存的 HTTP 服务器：展示名、标签与端点。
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
