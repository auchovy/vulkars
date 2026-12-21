// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! `.vkx` 插件数据与管理层（对应 TS `packages/vkx` 与插件数据相关的 core/server 模块）。
//!
//! 这里只处理插件包格式、路径、清单与入口解析、配置、本地发现、安装/卸载、注册表访问与 inbox
//! 语义；不执行插件代码，也不依赖内核状态机。`kernel` 负责把这些能力接到存储、命令与事件上。

pub mod bundle;
pub mod configuration;
pub mod download;
pub mod inbox;
pub mod installed;
pub mod local;
pub mod manifest;
pub mod paths;
pub mod registry;

use thiserror::Error;

/// 插件管理层错误；展示文本与 TS 侧错误文案保持一致，供 HTTP 与命令行直接透传。
#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum VkxError {
    #[error("{0}")]
    Invalid(String),
    #[error("{0}")]
    PluginNotFound(String),
    #[error("{0}")]
    ServiceUnavailable(String),
    #[error("storage error: {0}")]
    Storage(String),
}
