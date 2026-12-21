// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 插件目录解析（对应 TS `packages/vkx/src/paths.ts` 与 `packages/vkx/src/local.ts` 的固定根）。
//!
//! 所有路径都基于用户主目录解析；测试通过 `KernelConfig::home_directory` 把主目录指向临时目录，
//! 因而不会读写真实用户目录。

use std::path::{Path, PathBuf};

/// 解析用户主目录：显式配置优先，其次环境变量，最后退回当前目录。
pub fn resolve_home(configured: Option<&Path>) -> PathBuf {
    if let Some(home) = configured {
        return home.to_path_buf();
    }
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
        })
}

/// 一个插件的可写目录集合。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginDirs {
    /// 插件自有数据目录；卸载后保留，供 `onUninstall` 决定去留。
    pub data: PathBuf,
    /// 可重建缓存目录；卸载时删除。
    pub cache: PathBuf,
    /// 解释器环境目录；可重建，卸载时删除。
    pub runtime: PathBuf,
    /// 日志文件。
    pub log: PathBuf,
}

/// 插件相关目录的根。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginPaths {
    home: PathBuf,
}

impl PluginPaths {
    pub fn new(home: PathBuf) -> Self {
        Self { home }
    }

    pub fn home(&self) -> &Path {
        &self.home
    }

    /// 本地发现目录：一个插件 id 一个目录、一个版本一个子目录，里面放 `.vkx`。
    pub fn local_root(&self) -> PathBuf {
        self.home.join(".distribution").join("plugins")
    }

    /// 已安装包的解包目录：一个插件 id 一个目录。
    pub fn install_root(&self) -> PathBuf {
        self.home.join(".vulkara").join("vkx")
    }

    /// 解包暂存目录；必须在安装目录之外，避免监听到半成品后再 rename 失败。
    pub fn staging_root(&self) -> PathBuf {
        self.home.join(".vulkara").join("vkx-staging")
    }

    /// 所有插件数据目录的根。
    pub fn data_root(&self) -> PathBuf {
        self.home.join(".vulkara").join("plugin-data")
    }

    /// 指定插件的目录集合；id 中的路径分隔符替换为 `+`，保证 `@scope/name` 仍是单层目录。
    pub fn plugin(&self, id: &str) -> PluginDirs {
        let home_root = self.home.join(".vulkara");
        let safe_id = id.replace(['\\', '/'], "+");
        let rebuildable = if cfg!(windows) && drive_available() {
            PathBuf::from(r"D:\.vulkara")
        } else {
            home_root.clone()
        };
        PluginDirs {
            data: self.data_root().join(&safe_id),
            cache: rebuildable.join("plugin-cache").join(&safe_id),
            runtime: rebuildable.join("plugin-runtime").join(&safe_id),
            log: home_root
                .join("logs")
                .join("plugin")
                .join(format!("{safe_id}.log")),
        }
    }

    /// 插件的 `config.json` 路径。
    pub fn config_file(&self, id: &str) -> PathBuf {
        self.plugin(id).data.join("config.json")
    }
}

/// Windows 上 `D:\` 存在且可写时，把可重建目录放到那里；每次探测，不缓存。
#[cfg(windows)]
fn drive_available() -> bool {
    std::fs::metadata(r"D:\")
        .map(|metadata| metadata.is_dir() && !metadata.permissions().readonly())
        .unwrap_or(false)
}

#[cfg(not(windows))]
fn drive_available() -> bool {
    false
}
