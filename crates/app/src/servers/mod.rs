// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 远程服务器与服务连接管理（对应 `packages/app/src/servers`）。

pub(crate) mod address;
pub mod connect;
pub mod screen;
pub(crate) mod view;

pub use connect::ServerConnectDialog;
pub use screen::ConnectScreen;
