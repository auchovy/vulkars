// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! Vulkara 的 GPUI 设计系统：主题 token 与基础控件。
//!
//! 配色和尺寸取自 `packages/ui/src/styles/tokens`。组件不直接写色值；新增 token 先落在
//! [`theme`]，再被各功能 crate 引用。

pub mod composer;
pub mod editor;
pub mod explore;
pub mod home;
pub mod icons;
pub mod inbox;
pub mod knowledge;
pub mod markdown;
pub mod module;
pub mod new_session;
pub mod plugin;
pub mod providers;
pub mod scheduled;
pub mod selection;
pub mod servers;
pub mod session;
pub mod settings;
pub mod shell;
pub mod side_panel;
pub mod sidebar;
pub mod terminal;
pub mod theme;
pub mod voice;
pub mod widgets;
