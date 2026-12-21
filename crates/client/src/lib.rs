// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 与本地 Vulkara 服务通信的客户端（对应 `packages/client`）。
//!
//! 只依赖协议类型，不依赖 UI 或平台层；HTTP 调用与事件订阅在这一层收口。

pub mod api;
pub mod error;
pub mod events;
mod transport;

pub use api::Client;
pub use error::ClientError;
pub use events::{EventStream, LogStream};
