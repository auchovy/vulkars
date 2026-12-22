// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use crate::servers::address::{parse_url, server_address};

fn code_valid(code: &str) -> bool {
    !code.is_empty()
        && code
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-'))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PairingLink {
    pub urls: Vec<String>,
    pub code: String,
}

fn decode_pairing_payload(payload: &str) -> Option<(String, Vec<String>)> {
    let value: serde_json::Value = serde_json::from_str(payload).ok()?;
    let object = value.as_object()?;
    let code = object.get("code")?.as_str()?.to_owned();
    let urls = object
        .get("urls")?
        .as_array()?
        .iter()
        .map(|item| item.as_str().map(str::to_owned))
        .collect::<Option<Vec<_>>>()?;
    Some((code, urls))
}

/// 解析 `vulkara pair` 链接或二维码中的 `{"code","urls"}` 负载。
pub fn pairing_link(value: &str) -> Option<PairingLink> {
    let trimmed = value.trim();

    if trimmed.starts_with('{') {
        let (code, urls) = decode_pairing_payload(trimmed)?;

        if !code_valid(&code) {
            return None;
        }

        let mut seen = std::collections::HashSet::new();
        let mut addresses = Vec::new();

        for url in urls {
            if !seen.insert(url.clone()) {
                continue;
            }

            addresses.push(server_address(&url)?);
        }

        if addresses.is_empty() {
            return None;
        }

        return Some(PairingLink {
            urls: addresses,
            code,
        });
    }

    let url = parse_url(trimmed)?;

    if url.scheme != "http" && url.scheme != "https" {
        return None;
    }

    let code = url.path.strip_prefix("/auth/connect/")?;

    if code.is_empty() || code.contains('/') || !code_valid(code) {
        return None;
    }

    let address = server_address(&url.origin())?;

    Some(PairingLink {
        urls: vec![address],
        code: code.to_string(),
    })
}

/// 在配对链接输入框里直接输入的服务器地址：仅允许无路径的主机。
pub fn bare_server_address(value: &str) -> Option<String> {
    let address = server_address(value)?;
    let url = parse_url(&address)?;

    if url.path != "/" {
        return None;
    }

    let hostname = url.hostname();

    if hostname != "localhost"
        && !hostname.contains('.')
        && !hostname.starts_with('[')
        && url.port.is_none()
    {
        return None;
    }

    Some(address)
}

/// 旧版一次性凭据链接：`/connect#<credentials>` 或 `/connect?data=<credentials>`。
pub fn legacy_pairing_link(value: &str) -> bool {
    let Some(url) = parse_url(value.trim()) else {
        return false;
    };

    if url.scheme != "http" && url.scheme != "https" {
        return false;
    }

    url.path == "/connect"
        && (url.fragment.as_ref().is_some_and(|hash| hash.len() > 1) || url.query_is("data"))
}

fn is_ipv4_loopback(host: &str) -> bool {
    let parts = host.split('.').collect::<Vec<_>>();

    parts.len() == 4
        && parts[0] == "127"
        && parts[1..]
            .iter()
            .all(|part| !part.is_empty() && part.chars().all(|ch| ch.is_ascii_digit()))
}

/// HTTPS 页面连接非 loopback 的明文 HTTP 服务器会被浏览器拦截。
pub fn is_mixed_content(page: &str, address: &str) -> bool {
    let Some(page) = parse_url(page.trim()) else {
        return false;
    };

    if page.scheme != "https" {
        return false;
    }

    let Some(normalized) = server_address(address) else {
        return false;
    };
    let Some(url) = parse_url(&normalized) else {
        return false;
    };

    if url.scheme != "http" {
        return false;
    }

    let host = url.hostname().trim_end_matches('.');

    !(host == "localhost"
        || host.ends_with(".localhost")
        || host == "[::1]"
        || is_ipv4_loopback(host))
}
