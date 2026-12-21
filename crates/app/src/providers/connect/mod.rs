// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 供应商连接状态机、视图选择与连接对话框（对应 `packages/app/src/providers/connect/*`）。

mod dialog;
mod model;
mod state;
mod view;

pub use dialog::ConnectDialog;
pub use model::*;
pub use state::*;
pub use view::*;
