// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 设置界面共用的组合组件：弹窗外壳、导航与搜索。

pub mod dialog;
mod layout;
pub mod search;
pub mod sidebar;

pub use layout::{divider, group_title, setting_row};
