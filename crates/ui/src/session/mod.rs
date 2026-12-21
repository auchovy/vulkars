// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 会话页视觉组件：会话头、时间线与请求停靠。
//!
//! 组件只接收借用视图与 `Window`/`App` 级回调；会话状态、时间线模型与
//! 请求停靠状态机由 app 层维护并投影成视图。

pub mod header;
pub mod panel_head;
pub mod requests;
pub mod screen;
pub mod timeline;
