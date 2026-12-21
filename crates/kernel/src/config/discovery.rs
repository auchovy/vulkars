// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 配置文件发现（对应 TS `ConfigDiscovery`）。
//!
//! 返回按优先级从低到高排列的配置来源：全局配置目录、显式文件、目录树中的
//! `vulkara.json(c)`（含 legacy 文件名）、项目配置目录 `.vulkara`/`.aicraft`，
//! 以及系统托管目录。

use std::path::{Path, PathBuf};

pub(crate) const NAMES: [&str; 2] = ["vulkara.json", "vulkara.jsonc"];
pub(crate) const LEGACY_NAMES: [&str; 2] = ["aicraft.json", "aicraft.jsonc"];
const PROJECT_DIRECTORIES: [&str; 2] = [".vulkara", ".aicraft"];

/// 一次发现得到的配置来源。
#[derive(Clone, Debug, Default)]
pub(crate) struct Sources {
    /// 系统托管配置目录（存在时优先级最高）。
    pub system: Option<PathBuf>,
    pub global: PathBuf,
    pub explicit: Option<PathBuf>,
    /// 目录树中的配置文件，按优先级从低到高（祖先目录在前，近处目录在后）。
    pub direct: Vec<PathBuf>,
    /// 项目配置目录，按优先级从低到高。
    pub project: Vec<PathBuf>,
}

/// 平台系统配置目录；目录不存在时由调用方忽略。
pub(crate) fn system_directory() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        Some(PathBuf::from("/Library/Application Support/vulkara"))
    }
    #[cfg(target_os = "windows")]
    {
        std::env::var_os("ProgramData")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("C:\\ProgramData"))
            .join("vulkara")
            .into()
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        Some(PathBuf::from("/etc/vulkara"))
    }
}

/// 发现配置来源。
pub(crate) fn discover(
    directory: &Path,
    global: &Path,
    system: Option<&Path>,
    project: bool,
) -> Sources {
    let directory = absolute(directory);
    let global = absolute(global);
    let system = system.map(absolute).filter(|path| path.is_dir());
    let explicit = None;

    let mut direct_near_first = Vec::new();
    let mut project_near_first = Vec::new();
    if project && directory != global && system.as_ref() != Some(&directory) {
        for ancestor in ancestors(&directory) {
            if ancestor == global || system.as_ref() == Some(&ancestor) {
                break;
            }
            direct_near_first.extend(config_files(&ancestor));
            if let Some(project_dir) = project_directory(&ancestor) {
                project_near_first.push(project_dir);
            }
        }
    }
    direct_near_first.reverse();
    project_near_first.reverse();

    Sources {
        system,
        global,
        explicit,
        direct: direct_near_first,
        project: project_near_first,
    }
}

/// 某个目录当前的配置文件：存在当前文件名时只读当前文件，否则回退 legacy 文件。
pub(crate) fn config_files(directory: &Path) -> Vec<PathBuf> {
    let current: Vec<PathBuf> = NAMES
        .iter()
        .map(|name| directory.join(name))
        .filter(|path| path.is_file())
        .collect();
    if !current.is_empty() {
        return current;
    }
    LEGACY_NAMES
        .iter()
        .map(|name| directory.join(name))
        .filter(|path| path.is_file())
        .collect()
}

fn project_directory(directory: &Path) -> Option<PathBuf> {
    for name in PROJECT_DIRECTORIES {
        let candidate = directory.join(name);
        if candidate.is_dir() {
            return Some(candidate);
        }
    }
    None
}

fn ancestors(directory: &Path) -> Vec<PathBuf> {
    let mut result = Vec::new();
    let mut current = Some(directory);
    while let Some(path) = current {
        result.push(path.to_path_buf());
        current = path.parent();
    }
    result
}

fn absolute(path: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map(|cwd| cwd.join(path))
            .unwrap_or_else(|_| path.to_path_buf())
    }
}
