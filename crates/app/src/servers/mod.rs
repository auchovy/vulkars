// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 远程服务器与服务连接管理（对应 `packages/app/src/servers`）。

pub mod connect;
pub mod registry;
pub mod screen;
pub(crate) mod view;

pub use connect::ServerConnectDialog;
pub use registry::{
    ServerConnection, ServerHealth, ServerRegistry, ServerRowView, add_server_menu_view,
    server_health_indicator, server_label_view, server_row_menu_view, server_row_view,
};
pub use screen::ConnectScreen;
