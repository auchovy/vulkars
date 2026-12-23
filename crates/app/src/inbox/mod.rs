// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 收件箱模块：五种事项的模型与映射、筛选搜索、已读与处理记录，以及收件箱屏幕。
//!
//! 对外通过 [`Screen`] 暴露屏幕；模型与纯逻辑函数供测试和后续接线复用。
//! 对应 Electron `packages/app/src/inbox/`。

pub mod model;
pub mod screen;
pub mod source;
mod view;

pub use screen::Screen;
