// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 应用外壳布局：标题栏、左侧导航与右侧面板（对应 `packages/app/src/shell`）。

pub mod commands;
pub mod errors;
pub mod layout;
pub mod menu_bar;
pub mod notifications;
pub mod page;
pub mod side_panel;
pub mod sidebar;
pub(crate) mod sidebar_motion;
pub mod tabs;
pub mod titlebar;
pub(crate) mod view;
