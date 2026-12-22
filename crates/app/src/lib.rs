// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! Vulkara 桌面应用的状态与视图组合层。
//!
//! 每个功能域一个模块，对应 Electron 侧的 `packages/app/src/<domain>`；应用外壳固定在
//! [`shell`]，运行时适配在 [`runtime`]，跨屏幕路由契约在 [`navigation`]，
//! GPUI 的根视图在 [`root`]。

pub mod composer;
pub mod editor;
pub mod explore;
pub mod home;
pub mod inbox;
pub mod knowledge;
pub mod menu;
pub mod module;
pub mod navigation;
pub mod new_session;
pub mod plugin;
pub mod providers;
pub mod root;
pub mod runtime;
pub mod scheduled;
pub mod servers;
pub mod session;
pub mod settings;
pub mod shell;
pub mod terminal;
pub mod voice;
pub mod workspaces;
