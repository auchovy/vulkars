// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 后端 HTTP/SSE 传输层（对应 `packages/server`）。
//!
//! 这里只做协议适配：把请求转成 `kernel` 命令或只读查询，把 `kernel` 事件
//! 转成 SSE 帧。不得持有模型客户端、工具实现或直接发起外部调用。

mod auth;
pub mod config;
mod cors;
mod error;
mod handlers;
mod location;
mod pairing;
mod routes;
mod server_info;
mod sse;

use std::io;

use kernel::Kernel;
use tokio::net::TcpListener;

pub use server_info::connection_urls;

/// 传输层可选项：访问密码、额外 CORS 来源与对外展示地址。
#[derive(Clone, Debug, Default)]
pub struct ServerOptions {
    /// 可选的 Basic 访问密码；未配置或为空时不启用认证。
    pub password: Option<String>,
    /// 除内置规则外额外允许的 CORS 来源。
    pub cors: Vec<String>,
    /// `/api/info` 返回的连接地址。
    pub urls: Vec<String>,
}

/// 构建绑定到指定内核的 HTTP 路由器。
pub fn router(kernel: Kernel) -> axum::Router {
    router_with_options(kernel, ServerOptions::default())
}

/// 构建带传输选项的 HTTP 路由器。
pub fn router_with_options(
    kernel: Kernel,
    options: ServerOptions,
) -> axum::Router {
    routes::router(kernel, options)
}

/// 在给定监听器上提供 HTTP 服务，直到服务退出。
pub async fn serve(listener: TcpListener, kernel: Kernel) -> io::Result<()> {
    serve_with_options(listener, kernel, ServerOptions::default()).await
}

/// 在给定监听器上按传输选项提供 HTTP 服务。
pub async fn serve_with_options(
    listener: TcpListener,
    kernel: Kernel,
    options: ServerOptions,
) -> io::Result<()> {
    axum::serve(listener, router_with_options(kernel, options)).await
}
