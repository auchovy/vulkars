// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 模型供应商、模型列表与扩展显示（对应 `packages/app/src/providers`）。

pub mod catalog;
pub mod connect;
pub mod models;
pub(crate) mod view;

pub use connect::ConnectDialog;
pub use models::ModelList;
