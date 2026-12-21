// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 本地持久化（对应 `packages/desktop/src/main/storage` 与 `paths.ts`）。
//!
//! 保存应用设置、窗口状态、草稿与数据库迁移；优先使用 sqlite，不把散落文件当数据库。

pub mod draft;
pub mod paths;
pub mod settings;
pub mod state;
pub mod window;
