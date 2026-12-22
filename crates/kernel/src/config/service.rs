// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 配置加载、合并与快照（对应 TS `Config.entries` / `Config.snapshot`）。

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use protocol::config::{ConfigEntry, ConfigInfo, ConfigPatch, ModelConfig, ProviderConfig};
use protocol::model::{Compatibility, ModelLimit};

use super::discovery::{self, Sources};
use super::jsonc;
use super::update;
use super::variable;
use crate::error::KernelError;

/// 配置服务：按发现规则加载 JSONC 文档并合并出当前生效配置。
#[derive(Clone, Debug)]
pub(crate) struct ConfigService {
    directory: PathBuf,
    global: PathBuf,
    system: Option<PathBuf>,
    project: bool,
}

impl ConfigService {
    /// 生产配置：项目目录 + 默认（或显式）全局目录 + 平台系统目录。
    pub(crate) fn new(directory: PathBuf, global: Option<PathBuf>) -> Self {
        let global = global.unwrap_or_else(global_directory);
        Self {
            directory,
            global,
            system: discovery::system_directory(),
            project: true,
        }
    }

    /// 当前全部配置条目（从低到高优先级），全局可写文件带 `writable` 标记。
    pub(crate) fn entries(&self) -> Result<Vec<ConfigEntry>, KernelError> {
        let sources = discovery::discover(
            &self.directory,
            &self.global,
            self.system.as_deref(),
            self.project,
        );
        let mut entries = load_sources(&sources)?;
        mark_writable(&mut entries, &self.global);
        Ok(entries)
    }

    /// 加载并合并当前生效配置。
    pub(crate) fn snapshot(&self) -> Result<ConfigInfo, KernelError> {
        let entries = self.entries()?;
        Ok(merge_entries(&entries))
    }

    /// 把补丁写入全局配置文档；返回是否有文件内容变化。
    pub(crate) fn update(&self, patch: &ConfigPatch) -> Result<bool, KernelError> {
        update::apply_patch(&self.global, patch)
    }
}

pub(crate) fn global_directory() -> PathBuf {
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

fn load_sources(sources: &Sources) -> Result<Vec<ConfigEntry>, KernelError> {
    let mut entries = Vec::new();
    if sources.global.is_dir() {
        entries.extend(load_directory(&sources.global));
    }
    if let Some(explicit) = &sources.explicit {
        if let Some(entry) = load_file(explicit) {
            entries.push(entry);
        }
    }
    for file in &sources.direct {
        if let Some(entry) = load_file(file) {
            entries.push(entry);
        }
    }
    for directory in &sources.project {
        entries.extend(load_directory(directory));
    }
    if let Some(system) = &sources.system {
        if system.is_dir() {
            entries.extend(load_directory(system));
        }
    }
    Ok(entries)
}

fn load_directory(directory: &Path) -> Vec<ConfigEntry> {
    let mut entries: Vec<ConfigEntry> = discovery::config_files(directory)
        .iter()
        .filter_map(|file| load_file(file))
        .collect();
    entries.push(ConfigEntry::Directory {
        path: directory.to_string_lossy().into_owned(),
    });
    entries
}

fn load_file(path: &Path) -> Option<ConfigEntry> {
    let raw = std::fs::read_to_string(path).ok()?;
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    let text = variable::substitute(&raw, &path.to_string_lossy(), dir);
    let value = jsonc::parse(&text).ok()?;
    let info: ConfigInfo = serde_json::from_value(value).ok()?;
    Some(ConfigEntry::Document {
        path: Some(path.to_string_lossy().into_owned()),
        writable: None,
        info,
    })
}

fn mark_writable(entries: &mut [ConfigEntry], global: &Path) {
    let existing: HashSet<PathBuf> = discovery::NAMES
        .iter()
        .map(|name| global.join(name))
        .filter(|path| path.is_file())
        .collect();
    if existing.is_empty() {
        return;
    }
    for entry in entries.iter_mut() {
        let ConfigEntry::Document { path, writable, .. } = entry else {
            continue;
        };
        let Some(path) = path else {
            continue;
        };
        if existing.contains(Path::new(path)) {
            *writable = Some(true);
        }
    }
}

/// 按优先级从低到高合并全部文档。
pub(crate) fn merge_entries(entries: &[ConfigEntry]) -> ConfigInfo {
    let mut merged = ConfigInfo::default();
    for entry in entries {
        let ConfigEntry::Document { info, .. } = entry else {
            continue;
        };
        merged = merge_info(merged, info);
    }
    merged
}

fn merge_info(base: ConfigInfo, overlay: &ConfigInfo) -> ConfigInfo {
    let providers = match (base.providers, &overlay.providers) {
        (None, None) => None,
        (base, overlay) => {
            let mut merged = base.unwrap_or_default();
            if let Some(overlay) = overlay {
                for (id, provider) in overlay {
                    match merged.get_mut(id) {
                        Some(existing) => {
                            let existing = std::mem::take(existing);
                            *existing_ref(&mut merged, id) =
                                merge_provider(existing, provider.clone());
                        }
                        None => {
                            merged.insert(id.clone(), provider.clone());
                        }
                    }
                }
            }
            Some(merged)
        }
    };
    ConfigInfo {
        schema: overlay.schema.clone().or(base.schema),
        shell: overlay.shell.clone().or(base.shell),
        model: overlay.model.clone().or(base.model),
        default_agent: overlay.default_agent.clone().or(base.default_agent),
        update: overlay.update.or(base.update),
        share: overlay.share.or(base.share),
        enterprise: overlay.enterprise.clone().or(base.enterprise),
        username: overlay.username.clone().or(base.username),
        timezone: overlay.timezone.clone().or(base.timezone),
        permissions: overlay.permissions.clone().or(base.permissions),
        policies: overlay.policies.clone().or(base.policies),
        agents: overlay.agents.clone().or(base.agents),
        snapshots: overlay.snapshots.or(base.snapshots),
        watcher: overlay.watcher.clone().or(base.watcher),
        formatter: overlay.formatter.clone().or(base.formatter),
        lsp: overlay.lsp.clone().or(base.lsp),
        media: overlay.media.clone().or(base.media),
        tool_output: overlay.tool_output.clone().or(base.tool_output),
        mcp: overlay.mcp.clone().or(base.mcp),
        compaction: overlay.compaction.clone().or(base.compaction),
        skills: overlay.skills.clone().or(base.skills),
        commands: overlay.commands.clone().or(base.commands),
        instructions: overlay.instructions.clone().or(base.instructions),
        references: overlay.references.clone().or(base.references),
        websearch: overlay.websearch.clone().or(base.websearch),
        plugins: overlay.plugins.clone().or(base.plugins),
        worktree: overlay.worktree.clone().or(base.worktree),
        memory: overlay.memory.clone().or(base.memory),
        warming: overlay.warming.clone().or(base.warming),
        providers,
        experimental: overlay.experimental.clone().or(base.experimental),
    }
}

fn existing_ref<'a>(
    map: &'a mut std::collections::BTreeMap<String, ProviderConfig>,
    id: &str,
) -> &'a mut ProviderConfig {
    map.get_mut(id).expect("provider inserted above")
}

fn merge_provider(base: ProviderConfig, overlay: ProviderConfig) -> ProviderConfig {
    let models = match (base.models, overlay.models) {
        (None, None) => None,
        (base, overlay) => {
            let mut merged = base.unwrap_or_default();
            if let Some(overlay) = overlay {
                for (id, model) in overlay {
                    match merged.remove(&id) {
                        Some(existing) => {
                            merged.insert(id, merge_model(existing, model));
                        }
                        None => {
                            merged.insert(id, model);
                        }
                    }
                }
            }
            Some(merged)
        }
    };
    ProviderConfig {
        canonical: overlay.canonical.or(base.canonical),
        name: overlay.name.or(base.name),
        env: overlay.env.or(base.env),
        package: overlay.package.or(base.package),
        compatibility: merge_compatibility(base.compatibility, overlay.compatibility),
        settings: overlay.settings.or(base.settings),
        headers: match (base.headers, overlay.headers) {
            (None, None) => None,
            (base, overlay) => {
                let mut merged = base.unwrap_or_default();
                if let Some(overlay) = overlay {
                    merged.extend(overlay);
                }
                Some(merged)
            }
        },
        body: match (base.body, overlay.body) {
            (None, None) => None,
            (base, overlay) => Some(
                merge_json(
                    base.map(|value| serde_json::Value::Object(value.into_iter().collect()))
                        .unwrap_or(serde_json::Value::Null),
                    overlay
                        .map(|value| serde_json::Value::Object(value.into_iter().collect()))
                        .unwrap_or(serde_json::Value::Null),
                )
                .as_object()
                .map(|object| object.clone().into_iter().collect())
                .unwrap_or_default(),
            ),
        },
        models,
    }
}

fn merge_model(base: ModelConfig, overlay: ModelConfig) -> ModelConfig {
    ModelConfig {
        model_id: overlay.model_id.or(base.model_id),
        kind: overlay.kind.or(base.kind),
        family: overlay.family.or(base.family),
        name: overlay.name.or(base.name),
        release_date: overlay.release_date.or(base.release_date),
        compatibility: merge_compatibility(base.compatibility, overlay.compatibility),
        package: overlay.package.or(base.package),
        settings: overlay.settings.or(base.settings),
        headers: overlay.headers.or(base.headers),
        body: overlay.body.or(base.body),
        capabilities: overlay.capabilities.or(base.capabilities),
        variants: overlay.variants.or(base.variants),
        cost: overlay.cost.or(base.cost),
        disabled: overlay.disabled.or(base.disabled),
        limit: merge_limit(base.limit, overlay.limit),
    }
}

fn merge_limit(base: Option<ModelLimit>, overlay: Option<ModelLimit>) -> Option<ModelLimit> {
    match (base, overlay) {
        (None, None) => None,
        (base, overlay) => {
            let base = base.unwrap_or_default();
            let overlay = overlay.unwrap_or_default();
            Some(ModelLimit {
                context: if overlay.context == 0 {
                    base.context
                } else {
                    overlay.context
                },
                input: overlay.input.or(base.input),
                output: if overlay.output == 0 {
                    base.output
                } else {
                    overlay.output
                },
            })
        }
    }
}

fn merge_compatibility(
    base: Option<Compatibility>,
    overlay: Option<Compatibility>,
) -> Option<Compatibility> {
    match (base, overlay) {
        (None, None) => None,
        (base, overlay) => {
            let base = base.unwrap_or_default();
            let overlay = overlay.unwrap_or_default();
            Some(Compatibility {
                reasoning_field: overlay.reasoning_field.or(base.reasoning_field),
                require_reasoning: overlay.require_reasoning.or(base.require_reasoning),
                max_tokens_field: overlay.max_tokens_field.or(base.max_tokens_field),
                require_finish_reason: overlay.require_finish_reason.or(base.require_finish_reason),
                require_assistant_after_tool: overlay
                    .require_assistant_after_tool
                    .or(base.require_assistant_after_tool),
                supports_prompt_cache_key: overlay
                    .supports_prompt_cache_key
                    .or(base.supports_prompt_cache_key),
                stream_usage: overlay.stream_usage.or(base.stream_usage),
                cache_format: overlay.cache_format.or(base.cache_format),
                supports_thinking_block_binding: overlay
                    .supports_thinking_block_binding
                    .or(base.supports_thinking_block_binding),
                supports_effort_updates: overlay
                    .supports_effort_updates
                    .or(base.supports_effort_updates),
                media_input: overlay.media_input.or(base.media_input),
            })
        }
    }
}

fn merge_json(base: serde_json::Value, overlay: serde_json::Value) -> serde_json::Value {
    match (base, overlay) {
        (serde_json::Value::Object(base), serde_json::Value::Object(overlay)) => {
            let mut merged = base;
            for (key, value) in overlay {
                match merged.remove(&key) {
                    Some(existing) => {
                        merged.insert(key, merge_json(existing, value));
                    }
                    None => {
                        merged.insert(key, value);
                    }
                }
            }
            serde_json::Value::Object(merged)
        }
        (_, overlay) => overlay,
    }
}
