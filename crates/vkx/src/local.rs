// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 本地发现目录扫描（对应 TS `packages/vkx/src/local.ts`）。
//!
//! 目录结构是一个插件 id 一个目录、一个版本一个子目录，子目录里放一个 `.vkx` 文件。
//! 读取清单需要打开归档，因此结果按「文件路径 + mtime + size」生成的指纹缓存，目录内容
//! 变化时自动失效。

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::UNIX_EPOCH;

use protocol::plugin::{
    PluginLocalEntry, PluginLocalVersion,
};
use serde_json::Value;

use crate::manifest;
use crate::paths::PluginPaths;

#[derive(Clone)]
struct Cache {
    snapshot: String,
    entries: Vec<PluginLocalEntry>,
}

fn cache() -> &'static Mutex<HashMap<PathBuf, Cache>> {
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, Cache>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// 本地发现目录里的全部插件；每个插件只保留最新到旧排序的版本，按 id 升序返回。
pub fn list(home: &Path) -> Vec<PluginLocalEntry> {
    let directory = PluginPaths::new(home.to_path_buf()).local_root();
    let folders = read_directories(&directory);
    let snapshot = fingerprint(&directory, &folders);
    if let Ok(cache) = cache().lock() {
        if let Some(hit) = cache.get(&directory) {
            if hit.snapshot == snapshot {
                return hit.entries.clone();
            }
        }
    }
    let mut entries: Vec<PluginLocalEntry> = folders
        .iter()
        .filter_map(|folder| read(&directory, folder))
        .collect();
    entries.sort_by(|a, b| a.id.cmp(&b.id));
    if let Ok(mut cache) = cache().lock() {
        cache.insert(
            directory,
            Cache {
                snapshot,
                entries: entries.clone(),
            },
        );
    }
    entries
}

fn read_directories(directory: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return Vec::new();
    };
    let mut folders: Vec<String> = entries
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false))
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect();
    folders.sort();
    folders
}

fn fingerprint(directory: &Path, folders: &[String]) -> String {
    let mut ids: Vec<String> = folders
        .iter()
        .map(|folder| {
            let folder_path = directory.join(folder);
            let mut stamps: Vec<String> = read_directories(&folder_path)
                .into_iter()
                .map(|version| {
                    let version_path = folder_path.join(&version);
                    let bundle = read_names(&version_path)
                        .into_iter()
                        .find(|name| name.ends_with(".vkx"));
                    let Some(bundle) = bundle else {
                        return format!("{version}:none");
                    };
                    let metadata = std::fs::metadata(version_path.join(&bundle)).ok();
                    let mtime = metadata
                        .as_ref()
                        .and_then(|metadata| metadata.modified().ok())
                        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                        .map(|duration| duration.as_millis())
                        .unwrap_or(0);
                    let size = metadata.map(|metadata| metadata.len()).unwrap_or(0);
                    format!("{version}/{bundle}:{mtime}:{size}")
                })
                .collect();
            stamps.sort();
            format!("{folder}[{}]", stamps.join(","))
        })
        .collect();
    ids.sort();
    ids.join("|")
}

fn read_names(directory: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect();
    names.sort();
    names
}

struct Found {
    version: String,
    file: String,
    manifest: Option<Value>,
    details: Option<String>,
}

fn read(directory: &Path, id: &str) -> Option<PluginLocalEntry> {
    let folder = directory.join(id);
    let mut found: Vec<Found> = read_directories(&folder)
        .into_iter()
        .filter_map(|version| read_version(&folder, &version))
        .collect();
    found.sort_by(|a, b| manifest::compare_versions(&a.version, &b.version));
    found.reverse();
    if found.is_empty() {
        return None;
    }
    let display = found
        .iter()
        .filter_map(|entry| entry.manifest.as_ref())
        .find_map(manifest::display_of);
    let runtime = found
        .iter()
        .filter_map(|entry| entry.manifest.as_ref())
        .find_map(manifest::runtime_from_manifest);
    let details = found[0].details.clone();
    let versions = found
        .iter()
        .map(|entry| PluginLocalVersion {
            version: entry.version.clone(),
            file: entry.file.clone(),
            url: None,
            sha256: None,
            size: None,
        })
        .collect();
    Some(PluginLocalEntry {
        id: id.to_owned(),
        display,
        details,
        runtime,
        versions,
    })
}

fn read_version(directory: &Path, version: &str) -> Option<Found> {
    let folder = directory.join(version);
    let file = read_names(&folder)
        .into_iter()
        .find(|name| name.ends_with(".vkx"))?;
    let (parsed, details) = read_bundle(&folder.join(&file));
    if !has_known_category(parsed.as_ref()) {
        return None;
    }
    Some(Found {
        version: version.to_owned(),
        file,
        manifest: parsed,
        details,
    })
}

fn has_known_category(manifest: Option<&Value>) -> bool {
    let Some(manifest) = manifest else {
        return true;
    };
    let Some(display) = manifest.get("display").and_then(Value::as_object) else {
        return true;
    };
    match display.get("category") {
        None => true,
        Some(category) => category
            .as_str()
            .and_then(protocol::plugin::Category::from_id)
            .is_some(),
    }
}

fn read_bundle(file: &Path) -> (Option<Value>, Option<String>) {
    let Ok(bytes) = std::fs::read(file) else {
        return (None, None);
    };
    let Ok(entries) = archive::read(&bytes) else {
        return (None, None);
    };
    let manifest = entries
        .iter()
        .find(|entry| entry.path == "METAINF")
        .and_then(|entry| serde_json::from_slice::<Value>(&entry.bytes).ok());
    (manifest, manifest::readme_of(&entries))
}
