// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use super::link::is_mixed_content;
use super::state::{ConnectMethod, ServerConnectError, ServerConnectField};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServerConnectSurface {
    Screen,
    Dialog,
}

#[derive(Clone, Copy, Debug)]
pub struct ServerConnectErrorContext<'a> {
    pub surface: ServerConnectSurface,
    /// 仅 Web 应用设置，HTTPS 页面不能访问明文 HTTP 地址。
    pub page_href: Option<&'a str>,
}

/// 错误对应的 i18n key；`Redeem` 自带已本地化文本，返回 `None`。
pub fn server_connect_error_key(
    error: &ServerConnectError,
    context: &ServerConnectErrorContext<'_>,
    method: ConnectMethod,
) -> Option<&'static str> {
    match error {
        ServerConnectError::Redeem { .. } => None,
        ServerConnectError::LinkInvalid => Some("server.connect.link.invalid"),
        ServerConnectError::LinkLegacy => Some("server.connect.link.legacy"),
        ServerConnectError::AddressInvalid => Some("server.connect.address.invalid"),
        ServerConnectError::Unauthorized => Some(if method == ConnectMethod::Password {
            "server.connect.unauthorized"
        } else {
            "server.connect.unauthorizedLink"
        }),
        ServerConnectError::ConnectionFailed { url } => {
            if context
                .page_href
                .is_some_and(|page| is_mixed_content(page, url))
            {
                Some("server.connect.mixedContent")
            } else if context.surface == ServerConnectSurface::Screen {
                Some("server.connect.failed")
            } else {
                Some("dialog.server.add.error")
            }
        }
    }
}

fn localized_error(key: &str) -> &'static str {
    match key {
        "server.connect.link.invalid" => "这不是有效的配对链接。",
        "server.connect.link.legacy" => {
            "这个链接来自较旧版本的 Vulkara，请在服务器上运行 vulkara pair 获取新链接。"
        }
        "server.connect.address.invalid" => "请输入有效的 HTTP 或 HTTPS 服务器地址。",
        "server.connect.unauthorized" => "服务器拒绝了这些凭据，请检查后重试。",
        "server.connect.unauthorizedLink" => {
            "配对链接已失效或已被使用，请在服务器上再次运行 vulkara pair 获取新链接。"
        }
        "server.connect.mixedContent" => {
            "无法从 HTTPS 页面连接到 HTTP 服务器地址，请使用 HTTPS 服务器地址。"
        }
        "server.connect.failed" => "无法连接到服务器。请检查地址后重试。",
        "dialog.server.add.error" => "无法连接。请检查服务器地址后重试。",
        _ => "无法连接到服务器。",
    }
}

pub fn format_server_connect_error(
    error: &ServerConnectError,
    context: &ServerConnectErrorContext<'_>,
    method: ConnectMethod,
) -> String {
    if let ServerConnectError::Redeem { message } = error {
        return message.clone();
    }

    server_connect_error_key(error, context, method)
        .map(localized_error)
        .unwrap_or("无法连接到服务器。")
        .to_string()
}

/// 错误归属字段：被拒绝的密码标记密码字段，不可达的服务器标记地址字段。
pub fn server_connect_error_field(
    error: Option<&ServerConnectError>,
    method: ConnectMethod,
) -> Option<ServerConnectField> {
    let error = error?;

    match error {
        ServerConnectError::LinkInvalid | ServerConnectError::LinkLegacy => Some(
            if method == ConnectMethod::Password {
                ServerConnectField::Url
            } else {
                ServerConnectField::Link
            },
        ),
        ServerConnectError::AddressInvalid => Some(ServerConnectField::Url),
        ServerConnectError::Unauthorized => Some(if method == ConnectMethod::Password {
            ServerConnectField::Password
        } else {
            ServerConnectField::Link
        }),
        _ => Some(if method == ConnectMethod::Password {
            ServerConnectField::Url
        } else {
            ServerConnectField::Link
        }),
    }
}
