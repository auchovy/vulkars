// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 已安装插件目录扫描：把 `~/.vulkara/vkx/<id>` 的清单投影为协议插件条目
//! （对应 TS `packages/core/src/plugin/module.ts` 的条目组装与 `plugin.ts` 的 `slotInfo`）。

use std::collections::BTreeMap;
use std::path::Path;

use protocol::plugin::{
    GuiBundle, ManifestRuntime, PluginFeatures, PluginInfo, PluginRuntime, PluginSource,
    PluginState, PluginKind, RuntimePhase, RuntimeStatus, ManifestEntry,
};
use serde_json::Value;

use crate::manifest;
use crate::paths::PluginPaths;

/// 列出全部已安装插件，按 id 升序。
pub fn list(home: &Path) -> Vec<PluginInfo> {
    let plugins = PluginPaths::new(home.to_path_buf()).install_root();
    let Ok(entries) = std::fs::read_dir(&plugins) else {
        return Vec::new();
    };
    let mut ids: Vec<String> = entries
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false))
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| !name.starts_with('.'))
        .collect();
    ids.sort();
    ids.into_iter()
        .filter_map(|id| info(&plugins.join(&id)))
        .collect()
}

fn info(directory: &Path) -> Option<PluginInfo> {
    let parsed = manifest::read_manifest_json(directory).ok();
    let id = parsed
        .as_ref()
        .and_then(|value| value.get("id"))
        .and_then(Value::as_str)
        .map(str::to_owned)
        .or_else(|| {
            directory
                .file_name()
                .and_then(|name| name.to_str())
                .map(str::to_owned)
        })?;
    let version = parsed
        .as_ref()
        .and_then(|value| value.get("version"))
        .and_then(Value::as_str)
        .map(str::to_owned);
    let declared = parsed
        .as_ref()
        .map(manifest::declared_entries)
        .unwrap_or_default();
    let resolved = resolve_installed_entries(directory, &declared);
    let features = PluginFeatures {
        server: resolved.server.is_some(),
        tui: resolved.tui.is_some(),
        rpc: resolved.rpc.is_some(),
        gui: resolved.gui.is_some(),
    };
    let display = parsed.as_ref().and_then(manifest::display_of);
    let details = std::fs::read_to_string(directory.join("README.md"))
        .ok()
        .map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty());
    let runtime = parsed
        .as_ref()
        .and_then(|value| value.get("runtime"))
        .and_then(|value| manifest::runtime_of(Some(value)))
        .map(|_| runtime_placeholder());
    let path = directory.to_string_lossy().into_owned();
    Some(PluginInfo {
        id: Some(protocol::id::PluginId::new(id)),
        source: PluginSource::Local { path, version },
        features,
        state: PluginState::Active,
        display,
        details,
        runtime,
    })
}

/// 当前阶段尚不准备解释器环境，声明了运行时的插件保持 `preparing`，等待运行时接入后推进。
fn runtime_placeholder() -> PluginRuntime {
    PluginRuntime {
        status: RuntimeStatus::Preparing,
        phase: Some(RuntimePhase::Runtime),
        error: None,
        reference: None,
    }
}

fn resolve_installed_entries(directory: &Path, declared: &ManifestEntry) -> ManifestEntry {
    manifest::resolve_entries_lenient(declared, &|path: &str| {
        directory.join(path).is_file()
    })
}

/// 读取一个已安装插件的预构建 GUI bundle；没有可用 GUI 入口时返回 `None`。
pub fn gui_bundle(home: &Path, id: &str) -> Option<GuiBundle> {
    let directory = PluginPaths::new(home.to_path_buf())
        .install_root()
        .join(id);
    if !directory.is_dir() {
        return None;
    }
    let parsed = manifest::read_manifest_json(&directory).ok()?;
    let declared = manifest::declared_entries(&parsed);
    let resolved = resolve_installed_entries(&directory, &declared);
    let entry = resolved.gui?;
    let file = PluginKind::Gui
        .extensions()
        .iter()
        .map(|extension| directory.join(format!("{entry}{extension}")))
        .find(|path| path.is_file())?;
    let bytes = std::fs::read(&file).ok()?;
    let code = String::from_utf8_lossy(&bytes).into_owned();
    Some(GuiBundle {
        revision: archive::sha256_hex(&bytes),
        code,
        options: BTreeMap::new(),
    })
}

/// 已安装插件的运行时声明（供 runtime retry 判断是否存在）。
pub fn runtime_declaration(home: &Path, id: &str) -> Option<ManifestRuntime> {
    let directory = PluginPaths::new(home.to_path_buf())
        .install_root()
        .join(id);
    let parsed = manifest::read_manifest_json(&directory).ok()?;
    parsed
        .get("runtime")
        .and_then(|value| manifest::runtime_of(Some(value)))
}
