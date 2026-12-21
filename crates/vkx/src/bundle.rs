// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! `.vkx` 包安装、卸载与目录修复（对应 TS `packages/vkx/src/bundle.ts` 与 `host.ts` 的入口解析）。
//!
//! 安装先在安装目录之外的 staging 目录解包，校验清单与文件摘要后再整体 rename 进安装根，
//! 避免监听方加载到半成品；失败时清理 staging。

use std::cmp::Ordering;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};
use std::time::{SystemTime, UNIX_EPOCH};

use protocol::plugin::Manifest;

use crate::manifest;
use crate::paths::PluginPaths;
use crate::VkxError;

/// 宿主在运行时接管的模块；旧安装留下的链接必须清掉，避免钉死旧版本或悬空。
const HOST_MODULES: [&str; 3] = ["effect", "@vulkara/vkx", "@vulkara/schema"];

static TEMP_SEQUENCE: AtomicU64 = AtomicU64::new(1);

/// 安装输入：调用方可以显式给出已在磁盘上校验过的 bundle 文件，否则在本地发现区与常见目录查找。
pub struct InstallInput<'a> {
    pub id: &'a str,
    pub version: Option<&'a str>,
    pub config: &'a Path,
    pub cwd: &'a Path,
    pub home: &'a Path,
    pub vulkara_version: Option<&'a str>,
    pub file: Option<&'a Path>,
    pub replace: bool,
}

/// 安装结果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Installed {
    pub id: String,
    pub version: String,
    pub path: PathBuf,
}

/// 卸载结果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Uninstalled {
    pub id: String,
    pub removed: bool,
}

/// 安装一个 `.vkx` 包。
pub fn install(input: InstallInput<'_>) -> Result<Installed, VkxError> {
    let paths = PluginPaths::new(input.home.to_path_buf());
    let file = match input.file {
        Some(file) => file.to_path_buf(),
        None => find(&paths, input.id, input.version, input.config, input.cwd)?,
    };
    let bytes = std::fs::read(&file).map_err(|error| VkxError::Invalid(error.to_string()))?;
    let entries = archive::read(&bytes)
        .map_err(|error| VkxError::Invalid(error.to_string()))?;
    let manifest = manifest::parse_bundle_manifest(&entries, input.vulkara_version)
        .map_err(VkxError::Invalid)?;
    validate_bundle(&manifest, &input, &entries)?;

    let plugins = paths.install_root();
    std::fs::create_dir_all(&plugins)
        .map_err(|error| VkxError::Invalid(error.to_string()))?;
    let target = plugins.join(&manifest.id);

    if is_directory(&target) {
        let current = installed_version(&target, &manifest.version);
        if current == manifest.version && !input.replace {
            unlink_host_modules(&target)?;
            return Ok(Installed {
                id: manifest.id,
                version: current,
                path: target,
            });
        }
        remove_recursive(&target)?;
    }

    let staging = paths.staging_root();
    std::fs::create_dir_all(&staging)
        .map_err(|error| VkxError::Invalid(error.to_string()))?;
    let tmp = staging.join(format!(
        "{}.tmp-{}",
        manifest.id.replace(['/', '\\'], "+"),
        random_suffix()
    ));
    std::fs::create_dir_all(&tmp)
        .map_err(|error| VkxError::Invalid(error.to_string()))?;
    let result = (|| -> Result<(), VkxError> {
        archive::extract_entries(&entries, &tmp)
            .map_err(|error| VkxError::Invalid(error.to_string()))?;
        unlink_host_modules(&tmp)?;
        // 宿主模块由运行时统一提供，不再把宿主包链接进插件目录。
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|error| VkxError::Invalid(error.to_string()))?;
        }
        std::fs::rename(&tmp, &target)
            .map_err(|error| VkxError::Invalid(error.to_string()))?;
        touch(&plugins);
        Ok(())
    })();
    if let Err(error) = result {
        let _ = remove_recursive(&tmp);
        return Err(error);
    }
    Ok(Installed {
        id: manifest.id,
        version: manifest.version,
        path: target,
    })
}

fn validate_bundle(
    manifest: &Manifest,
    input: &InstallInput<'_>,
    entries: &[archive::Entry],
) -> Result<(), VkxError> {
    if manifest.api_version != 1.0 {
        return Err(VkxError::Invalid(format!(
            "This bundle needs a newer Vulkara (format {}). Update the app first.",
            manifest.api_version
        )));
    }
    if manifest.id != input.id {
        return Err(VkxError::Invalid(format!(
            "This bundle is {}, not {}.",
            manifest.id, input.id
        )));
    }
    if let Some(version) = input.version {
        if manifest.version != version {
            return Err(VkxError::Invalid(format!(
                "This bundle is version {}, not {version}.",
                manifest.version
            )));
        }
    }
    for declared in manifest.files.iter().flatten() {
        let Some(entry) = entries
            .iter()
            .find(|entry| entry.path == declared.path)
        else {
            return Err(VkxError::Invalid(format!(
                "This bundle is incomplete: {} is missing.",
                declared.path
            )));
        };
        let digest = archive::sha256_hex(&entry.bytes);
        if digest != declared.sha256 {
            return Err(VkxError::Invalid(format!(
                "This bundle is damaged: {} does not match its checksum.",
                declared.path
            )));
        }
    }
    Ok(())
}

/// 查找待安装的 `.vkx`：先看本地发现目录，再回退到桌面、下载、当前目录与旧配置目录。
fn find(
    paths: &PluginPaths,
    id: &str,
    version: Option<&str>,
    config: &Path,
    cwd: &Path,
) -> Result<PathBuf, VkxError> {
    if let Some(file) = find_local(paths, id, version) {
        return Ok(file);
    }
    let home = paths.home();
    let folders = [
        home.join("Desktop"),
        home.join("Downloads"),
        home.join("desktop"),
        home.join("downloads"),
        cwd.to_path_buf(),
        config.join("plugins"),
    ];
    let mut candidates: Vec<(PathBuf, SystemTime)> = Vec::new();
    for folder in folders {
        let Ok(entries) = std::fs::read_dir(&folder) else {
            continue;
        };
        for entry in entries.filter_map(Result::ok) {
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            if !name.starts_with(id) || !name.ends_with(".vkx") {
                continue;
            }
            let path = folder.join(&name);
            let Ok(metadata) = std::fs::metadata(&path) else {
                continue;
            };
            if !metadata.is_file() {
                continue;
            }
            let mtime = metadata
                .modified()
                .unwrap_or(UNIX_EPOCH);
            candidates.push((path, mtime));
        }
    }
    if candidates.is_empty() {
        let local_root = paths.local_root();
        let suffix = match version {
            Some(version) if !version.is_empty() => format!("@{version}"),
            _ => String::new(),
        };
        return Err(VkxError::Invalid(format!(
            "No {id}{suffix} bundle was found in {}. Pack it there, then install.",
            local_root.display()
        )));
    }
    candidates.sort_by(|a, b| b.1.cmp(&a.1));
    Ok(candidates.remove(0).0)
}

fn find_local(
    paths: &PluginPaths,
    id: &str,
    version: Option<&str>,
) -> Option<PathBuf> {
    let directory = paths.local_root().join(id);
    let Ok(entries) = std::fs::read_dir(&directory) else {
        return None;
    };
    let mut names: Vec<String> = entries
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false))
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect();
    names.sort_by(|a, b| manifest::compare_versions(a, b));
    let version = match version {
        Some(version) => version.to_owned(),
        None => names.last()?.clone(),
    };
    let folder = directory.join(version);
    let mut files: Vec<String> = std::fs::read_dir(&folder)
        .ok()?
        .filter_map(Result::ok)
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect();
    files.sort();
    let file = files.into_iter().find(|name| name.ends_with(".vkx"))?;
    Some(folder.join(file))
}

/// 卸载已安装的包；旧版本安装过的 `config/plugins/<id>` 也一并清理。
pub fn uninstall(
    id: &str,
    home: &Path,
    config: &Path,
) -> Result<Uninstalled, VkxError> {
    let paths = PluginPaths::new(home.to_path_buf());
    let plugins = paths.install_root();
    let targets = [plugins.join(id), config.join("plugins").join(id)];
    let removed = targets.iter().any(|target| is_directory(target));
    for target in &targets {
        if target.exists() {
            remove_recursive(target)?;
        }
    }
    touch(&plugins);
    Ok(Uninstalled {
        id: id.to_owned(),
        removed,
    })
}

/// 启动时修复已安装目录并清理中断安装留下的 staging。
pub fn reconcile_installed(home: &Path) -> Result<(), VkxError> {
    let paths = PluginPaths::new(home.to_path_buf());
    let plugins = paths.install_root();
    if let Ok(entries) = std::fs::read_dir(&plugins) {
        for entry in entries.filter_map(Result::ok) {
            if entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false) {
                unlink_host_modules(&entry.path())?;
            }
        }
    }
    let staging = paths.staging_root();
    if staging.exists() {
        remove_recursive(&staging)?;
    }
    Ok(())
}

/// 删除插件目录里旧的宿主模块副本或链接。
pub fn unlink_host_modules(directory: &Path) -> Result<(), VkxError> {
    let modules = directory.join("node_modules");
    for name in HOST_MODULES {
        let mut target = modules.clone();
        for part in name.split('/') {
            target.push(part);
        }
        if target.exists() || std::fs::symlink_metadata(&target).is_ok() {
            remove_recursive(&target)?;
        }
    }
    Ok(())
}

fn installed_version(target: &Path, fallback: &str) -> String {
    let Ok(text) = std::fs::read_to_string(target.join("METAINF")) else {
        return fallback.to_owned();
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
        return fallback.to_owned();
    };
    value
        .get("version")
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned)
        .unwrap_or_else(|| fallback.to_owned())
}

fn is_directory(path: &Path) -> bool {
    std::fs::metadata(path)
        .map(|metadata| metadata.is_dir())
        .unwrap_or(false)
}

fn remove_recursive(path: &Path) -> Result<(), VkxError> {
    let metadata = match std::fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(VkxError::Invalid(error.to_string())),
    };
    let result = if metadata.file_type().is_symlink() {
        std::fs::remove_file(path)
    } else if metadata.is_dir() {
        std::fs::remove_dir_all(path)
    } else {
        std::fs::remove_file(path)
    };
    match result {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(VkxError::Invalid(error.to_string())),
    }
}

fn touch(directory: &Path) {
    if let Ok(file) = std::fs::File::open(directory) {
        let _ = file.set_modified(SystemTime::now());
    }
}

fn random_suffix() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or_default();
    let sequence = TEMP_SEQUENCE.fetch_add(1, AtomicOrdering::Relaxed);
    format!("{nanos:x}{sequence:x}")
}

/// 供调用方比较版本排序（与本地发现一致）。
pub fn compare_versions(left: &str, right: &str) -> Ordering {
    manifest::compare_versions(left, right)
}
