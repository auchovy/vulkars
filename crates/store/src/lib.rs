// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 客户端本地持久化（对应 `packages/desktop/src/main/storage` 与 `paths.ts`）。
//!
//! 保存应用设置、窗口状态、草稿与数据库迁移；所有数据统一落在客户端自己的
//! SQLite 数据库，不把散落文件当数据库。

mod database;
pub mod draft;
mod error;
pub mod paths;
pub mod settings;
pub mod state;
pub mod window;

pub use error::StoreError;
