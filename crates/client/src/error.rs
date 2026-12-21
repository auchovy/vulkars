// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 客户端错误类型。

use thiserror::Error;

/// 调用本地服务时可能出现的错误。
#[derive(Debug, Error, PartialEq, Eq)]
pub enum ClientError {
    /// 连接失败或读取响应体失败。
    #[error("transport error: {0}")]
    Transport(String),
    /// 服务端返回非 2xx 状态码。
    #[error("HTTP {status}: {message}")]
    Status {
        status: u16,
        message: String,
        kind: Option<String>,
    },
    /// 响应体或事件帧无法解析。
    #[error("decode error: {0}")]
    Decode(String),
}
