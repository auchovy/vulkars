// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 知识库模块：域模型、工作区状态与屏幕视图。
//!
//! 对外只通过 [`Screen`] 暴露屏幕；模型与纯逻辑函数供测试和后续接线复用。
//! 对应 Electron `packages/app/src/knowledge/`。

pub mod model;
pub mod screen;
mod view;
pub mod workspace;

pub use screen::Screen;
