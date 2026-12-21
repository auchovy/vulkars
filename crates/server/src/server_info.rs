// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 服务端元信息与连接地址（对应 `server-info.ts` 与 `handlers/server.ts`）。

use protocol::server::{ServerCapabilities, ServerInfo, ServerPaths};

/// 生成 `/api/info` 响应体。
pub(crate) fn build(urls: Vec<String>) -> ServerInfo {
    ServerInfo {
        name: "vulkara".to_owned(),
        version: env!("CARGO_PKG_VERSION").to_owned(),
        pid: std::process::id(),
        hostname: hostname(),
        urls,
        paths: ServerPaths {
            tmp: global_tmp(),
        },
        capabilities: Some(ServerCapabilities {
            persistent_pty: Some(false),
        }),
    }
}

/// 监听通配地址时展开环回与网卡地址，否则只返回监听地址本身。
pub fn connection_urls(host: &str, port: u16) -> Vec<String> {
    let family = match host {
        "0.0.0.0" => Some(false),
        "::" | "[::]" => Some(true),
        _ => None,
    };
    let Some(ipv6) = family else {
        return vec![format_url(host, port)];
    };
    let loopback = if ipv6 { "[::1]" } else { "127.0.0.1" };
    let mut urls = Vec::new();
    for address in std::iter::once(loopback.to_owned())
        .chain(interface_addresses(ipv6))
    {
        let url = format_url(&address, port);
        if !urls.contains(&url) {
            urls.push(url);
        }
    }
    urls
}

fn format_url(host: &str, port: u16) -> String {
    if host.contains(':') && !host.starts_with('[') {
        format!("http://[{host}]:{port}")
    } else {
        format!("http://{host}:{port}")
    }
}

fn global_tmp() -> String {
    std::env::temp_dir()
        .join("vulkara")
        .to_string_lossy()
        .into_owned()
}

#[cfg(unix)]
fn hostname() -> Option<String> {
    let mut buffer = [0u8; 256];
    // SAFETY: `buffer` is valid for writes of `buffer.len()` bytes.
    let result = unsafe {
        libc::gethostname(buffer.as_mut_ptr().cast(), buffer.len())
    };
    if result != 0 {
        return None;
    }
    let end = buffer
        .iter()
        .position(|&byte| byte == 0)
        .unwrap_or(buffer.len());
    String::from_utf8(buffer[..end].to_vec())
        .ok()
        .filter(|value| !value.is_empty())
}

#[cfg(not(unix))]
fn hostname() -> Option<String> {
    std::env::var("COMPUTERNAME")
        .ok()
        .filter(|value| !value.is_empty())
}

#[cfg(unix)]
fn interface_addresses(ipv6: bool) -> Vec<String> {
    let mut list: *mut libc::ifaddrs = std::ptr::null_mut();
    // SAFETY: `getifaddrs` allocates a linked list into `list`.
    if unsafe { libc::getifaddrs(&mut list) } != 0 {
        return Vec::new();
    }
    let mut result = Vec::new();
    let mut cursor = list;
    while !cursor.is_null() {
        // SAFETY: `cursor` points to an entry owned by the list.
        let entry = unsafe { &*cursor };
        if !entry.ifa_addr.is_null() && interface_usable(entry.ifa_flags) {
            if let Some(address) = entry_address(entry.ifa_addr, ipv6) {
                result.push(address);
            }
        }
        cursor = unsafe { (*cursor).ifa_next };
    }
    // SAFETY: `list` was allocated by `getifaddrs`.
    unsafe { libc::freeifaddrs(list) };
    result
}

#[cfg(not(unix))]
fn interface_addresses(_ipv6: bool) -> Vec<String> {
    Vec::new()
}

#[cfg(unix)]
fn interface_usable(flags: u32) -> bool {
    let up = libc::IFF_UP as u32;
    let loopback = libc::IFF_LOOPBACK as u32;
    flags & up != 0 && flags & loopback == 0
}

#[cfg(unix)]
fn entry_address(address: *const libc::sockaddr, ipv6: bool) -> Option<String> {
    // SAFETY: `address` is non-null and its family decides the concrete layout.
    let family = unsafe { (*address).sa_family as i32 };
    if ipv6 {
        if family != libc::AF_INET6 as i32 {
            return None;
        }
        // SAFETY: family is AF_INET6, so the pointer is a sockaddr_in6.
        let addr = unsafe { &*(address.cast::<libc::sockaddr_in6>()) };
        let ip = std::net::Ipv6Addr::from(addr.sin6_addr.s6_addr);
        return (!ip.is_unspecified() && !ip.is_loopback()).then(|| ip.to_string());
    }
    if family != libc::AF_INET as i32 {
        return None;
    }
    // SAFETY: family is AF_INET, so the pointer is a sockaddr_in.
    let addr = unsafe { &*(address.cast::<libc::sockaddr_in>()) };
    let octets = u32::from_be(addr.sin_addr.s_addr).to_be_bytes();
    let ip = std::net::Ipv4Addr::from(octets);
    (!ip.is_unspecified() && !ip.is_loopback()).then(|| ip.to_string())
}
