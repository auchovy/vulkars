// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 定时任务模块：Cron 解析、重复规则、中文描述、列表状态机与屏幕视图。
//!
//! 对外通过 [`Screen`] 暴露屏幕；模型与纯逻辑函数供测试和后续接线复用。
//! 对应 Electron `packages/app/src/scheduled/`。

pub mod cron;
pub mod describe;
pub mod machine;
pub mod model;
pub mod recurrence;
pub mod screen;
mod view;

pub use screen::Screen;
