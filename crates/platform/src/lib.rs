// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 原生平台能力，对应 Electron 主进程的 `packages/desktop/src/main`：
//! 窗口、原生菜单、深链、单实例、文件选择、生命周期、诊断与更新。

pub mod deep_link;
pub mod diagnostics;
pub mod files;
pub mod lifecycle;
pub mod menu;
pub mod single_instance;
pub mod update;
pub mod window;
