// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 内核配置：启动配置（`KernelConfig`）与 Vulkara 配置文件服务。
//!
//! 配置服务按 `packages/core/src/config*` 的模块边界拆分为变量替换、来源发现、
//! JSONC 读写、加载合并与补丁写入；文档按优先级从低到高排列，后者覆盖前者。

mod discovery;
pub(crate) mod jsonc;
mod service;
mod update;
pub mod variable;

use std::fmt;
use std::path::PathBuf;

use protocol::model::{ModelRef, ProviderId};

pub(crate) use service::ConfigService;
pub use service::global_directory;

/// 内核启动配置。
#[derive(Clone, Debug)]
pub struct KernelConfig {
    /// 模型提供商列表；按 id 与 [`ModelRef::provider`] 匹配。
    pub providers: Vec<ProviderConfig>,
    /// 默认模型；当前每个回合使用该模型。
    pub default_model: Option<ModelRef>,
    /// 系统提示词。
    pub system_prompt: String,
    /// 单个回合允许的最大模型步数。
    pub max_steps: usize,
    /// 工具工作区的宿主目录；挂载到虚拟路径 `/workspace`。
    /// 未配置时使用纯内存文件系统，不触碰宿主文件。
    pub workspace_root: Option<PathBuf>,
    /// SQLite 会话数据库路径；未配置时使用内存存储，重启即丢失。
    pub database_path: Option<PathBuf>,
    /// 项目配置发现目录；未配置时使用进程当前目录。
    pub config_directory: Option<PathBuf>,
    /// 全局配置目录；未配置时使用平台默认目录（或 `VULKARS_CONFIG_DIR`）。
    pub config_global_directory: Option<PathBuf>,
    /// 用户主目录；插件目录（`.distribution/plugins`、`.vulkara`）都基于它解析，
    /// 未配置时使用平台默认主目录。测试可显式指向临时目录实现隔离。
    pub home_directory: Option<PathBuf>,
}

impl Default for KernelConfig {
    fn default() -> Self {
        Self {
            providers: Vec::new(),
            default_model: None,
            system_prompt: crate::prompt::default_prompt().to_owned(),
            max_steps: 16,
            workspace_root: None,
            database_path: None,
            config_directory: None,
            config_global_directory: None,
            home_directory: None,
        }
    }
}

/// OpenAI 兼容 provider 的连接配置。
#[derive(Clone)]
pub struct ProviderConfig {
    pub id: ProviderId,
    /// 接口根地址，例如 `https://api.openai.com/v1`。
    pub base_url: String,
    pub api_key: Option<String>,
}

impl fmt::Debug for ProviderConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ProviderConfig")
            .field("id", &self.id)
            .field("base_url", &self.base_url)
            .field("api_key", &self.api_key.as_ref().map(|_| "<redacted>"))
            .finish()
    }
}
