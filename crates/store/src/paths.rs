// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 配置、数据与缓存目录解析（对应 `paths.ts`）。

use std::path::PathBuf;

/// 客户端数据库文件名；与 server 的 `vulkars.db` 分库。
const DATABASE_FILE: &str = "client.db";

/// 用户配置目录：`VULKARS_CONFIG_DIR` 优先，其次 `XDG_CONFIG_HOME`，
/// 默认落到用户主目录下的 `.config/vulkars`。
pub fn config_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("VULKARS_CONFIG_DIR").filter(|value| !value.is_empty()) {
        return PathBuf::from(dir);
    }
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_default();
    let xdg = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".config"));
    xdg.join("vulkars")
}

/// 客户端本地 SQLite 数据库路径。
pub fn database_path() -> PathBuf {
    config_dir().join(DATABASE_FILE)
}
