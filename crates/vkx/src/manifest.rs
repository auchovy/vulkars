// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! `METAINF` 清单解析、入口解析与版本比较（对应 TS `packages/vkx/src/bundle.ts`、
//! `packages/vkx/src/host.ts` 与 `packages/vkx/src/local.ts`）。
//!
//! 安装校验失败的消息与 TS 保持同文，便于直接对照；本地发现读取清单时宽松得多，
//! 不因缺少可选字段拒绝展示。

use std::cmp::Ordering;

use protocol::plugin::{
    Category, ConfigurationProperty, Manifest, ManifestDisplay, ManifestEntry, ManifestFile,
    ManifestRequires, ManifestRuntime, ManifestSkill, PluginConfiguration, PluginDisplay,
    PluginKind, SkillBrief,
};
use serde_json::Value;

use super::configuration::validate_property_value;

/// 每种部件旧版入口的相对路径；只在清单没有为标准入口声明对应部件时回退。
const LEGACY_ENTRYPOINTS: [(&str, &[&str]); 4] = [
    ("server", &["server/index", "src/index", "index"]),
    ("tui", &["tui/index", "tui"]),
    ("rpc", &["rpc/index", "rpc"]),
    ("gui", &["gui/index", "gui-experimental"]),
];

/// 校验一个入口路径是否符合 `main` 标准：无扩展名、相对路径、以 `/main` 结尾且不含 `..`。
pub fn is_entrypoint(value: &str) -> bool {
    if value.starts_with('/') || value.starts_with("./") {
        return false;
    }
    let parts: Vec<&str> = value.split('/').collect();
    if parts.len() < 2 || parts.last().copied() != Some("main") {
        return false;
    }
    parts
        .iter()
        .all(|part| !part.is_empty() && *part != ".." && !part.contains('\\'))
}

/// 部件可接受的扩展名，按尝试顺序排列。
pub fn extensions(kind: PluginKind) -> &'static [&'static str] {
    kind.extensions()
}

fn legacy_entrypoints(kind: PluginKind) -> &'static [&'static str] {
    let name = kind.id();
    LEGACY_ENTRYPOINTS
        .iter()
        .find(|(key, _)| *key == name)
        .map(|(_, values)| *values)
        .unwrap_or(&[])
}

/// 从清单 JSON 的 `entry` 字段解出可用的声明；任一已声明项非法时整体作废并回退旧路径。
pub fn declared_entries(manifest: &Value) -> ManifestEntry {
    let Some(entry) = manifest.get("entry").and_then(Value::as_object) else {
        return ManifestEntry::default();
    };
    let mut declared = ManifestEntry::default();
    for kind in PluginKind::ALL {
        let Some(raw) = entry.get(kind.id()) else {
            continue;
        };
        let Some(value) = raw.as_str().filter(|value| is_entrypoint(value)) else {
            return ManifestEntry::default();
        };
        declared.set(kind, value.to_owned());
    }
    declared
}

fn entry_candidates(kind: PluginKind, declared: Option<&str>) -> Vec<String> {
    let mut candidates: Vec<String> = Vec::new();
    if let Some(declared) = declared {
        candidates.push(declared.to_owned());
    }
    for legacy in legacy_entrypoints(kind) {
        let value = (*legacy).to_owned();
        if !candidates.contains(&value) {
            candidates.push(value);
        }
    }
    candidates
}

fn expected_path(kind: PluginKind, entrypoint: &str) -> String {
    format!("{entrypoint} ({})", extensions(kind).join(", "))
}

fn entry_files(kind: PluginKind, declared: Option<&str>) -> String {
    entry_candidates(kind, declared)
        .iter()
        .flat_map(|candidate| {
            extensions(kind)
                .iter()
                .map(move |extension| format!("{candidate}{extension}"))
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn resolve_kind(
    kind: PluginKind,
    declared: Option<&str>,
    has_file: &dyn Fn(&str) -> bool,
) -> Result<Option<String>, String> {
    let wanted = declared;
    let found = entry_candidates(kind, wanted)
        .into_iter()
        .find(|candidate| {
            extensions(kind)
                .iter()
                .any(|extension| has_file(&format!("{candidate}{extension}")))
        });
    if let Some(found) = found {
        return Ok(Some(found));
    }
    if wanted.is_none() && kind != PluginKind::Server {
        return Ok(None);
    }
    let expected = wanted
        .map(str::to_owned)
        .unwrap_or_else(|| format!("{}/main", kind.id()));
    Err(format!(
        "This plugin bundle has no {} entry. Expected {}; tried {}.",
        kind.id(),
        expected_path(kind, &expected),
        entry_files(kind, wanted)
    ))
}

/// 严格解析入口：server 必须存在，声明了却找不到的其他部件也被拒绝。
pub fn resolve_entries(
    declared: &ManifestEntry,
    has_file: &dyn Fn(&str) -> bool,
) -> Result<ManifestEntry, String> {
    let mut resolved = ManifestEntry::default();
    for kind in PluginKind::ALL {
        if let Some(found) = resolve_kind(kind, declared.get(kind), has_file)? {
            resolved.set(kind, found);
        }
    }
    Ok(resolved)
}

/// 宽松解析入口：只收集实际找到的部件，不因缺失报错。
pub fn resolve_entries_lenient(
    declared: &ManifestEntry,
    has_file: &dyn Fn(&str) -> bool,
) -> ManifestEntry {
    let mut resolved = ManifestEntry::default();
    for kind in PluginKind::ALL {
        let wanted = declared.get(kind);
        let found = entry_candidates(kind, wanted)
            .into_iter()
            .find(|candidate| {
                extensions(kind)
                    .iter()
                    .any(|extension| has_file(&format!("{candidate}{extension}")))
            });
        if let Some(found) = found {
            resolved.set(kind, found);
        }
    }
    resolved
}

fn value_text(value: Option<&Value>) -> Option<String> {
    value.and_then(Value::as_str).map(str::to_owned)
}

fn category_name(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

fn parse_display(input: Option<&Value>) -> Result<Option<ManifestDisplay>, String> {
    let Some(input) = input else {
        return Ok(None);
    };
    if !input.is_object() {
        return Err("This plugin bundle has an unreadable display.".to_owned());
    }
    let Some(object) = input.as_object() else {
        return Err("This plugin bundle has an unreadable display.".to_owned());
    };
    let name = value_text(object.get("name"));
    let description = value_text(object.get("description"));
    let (Some(name), Some(description)) = (name, description) else {
        return Err("This plugin bundle has a display without a name and description.".to_owned());
    };
    let category = match object.get("category") {
        None => None,
        Some(value) => {
            let parsed = value.as_str().and_then(Category::from_id);
            if parsed.is_none() {
                return Err(format!(
                    "This plugin bundle has an unknown display category: {}. The client only accepts {}.",
                    category_name(value),
                    Category::ALL
                        .iter()
                        .map(|category| category.id())
                        .collect::<Vec<_>>()
                        .join(", ")
                ));
            }
            parsed
        }
    };
    let tools = match object.get("tools") {
        None => None,
        Some(value) => {
            let Some(items) = value.as_array() else {
                return Err(
                    "This plugin bundle has a display tool list that is not text.".to_owned(),
                );
            };
            let mut tools = Vec::with_capacity(items.len());
            for item in items {
                let Some(text) = item.as_str() else {
                    return Err(
                        "This plugin bundle has a display tool list that is not text.".to_owned(),
                    );
                };
                tools.push(text.to_owned());
            }
            Some(tools)
        }
    };
    let icon = match object.get("icon") {
        None => None,
        Some(value) => match value.as_str() {
            Some(text) => Some(text.to_owned()),
            None => {
                return Err("This plugin bundle has a display icon that is not text.".to_owned());
            }
        },
    };
    Ok(Some(ManifestDisplay {
        name,
        description,
        author: value_text(object.get("author")),
        repository: value_text(object.get("repository")),
        category,
        tools,
        icon,
    }))
}

fn parse_skills(
    input: Option<&Value>,
    has_file: Option<&dyn Fn(&str) -> bool>,
) -> Result<Option<Vec<ManifestSkill>>, String> {
    let Some(input) = input else {
        return Ok(None);
    };
    let Some(items) = input.as_array() else {
        return Err("This plugin bundle has an unreadable skills list.".to_owned());
    };
    let mut skills = Vec::with_capacity(items.len());
    for item in items {
        let Some(object) = item.as_object() else {
            return Err("This plugin bundle has an unreadable skill.".to_owned());
        };
        let id = value_text(object.get("id"));
        let name = value_text(object.get("name"));
        let description = value_text(object.get("description"));
        let path = value_text(object.get("path"));
        let (Some(id), Some(name), Some(description), Some(path)) = (id, name, description, path)
        else {
            return Err(
                "This plugin bundle has a skill without an id, name, description and path."
                    .to_owned(),
            );
        };
        if let Some(has_file) = has_file {
            if !has_file(&path) {
                return Err(format!(
                    "This plugin bundle is incomplete: {path} is missing."
                ));
            }
        }
        skills.push(ManifestSkill {
            id,
            name,
            description,
            path,
            icon: value_text(object.get("icon")),
        });
    }
    Ok(Some(skills))
}

fn parse_assets(input: Option<&Value>) -> Result<Option<Vec<String>>, String> {
    let Some(input) = input else {
        return Ok(None);
    };
    let Some(items) = input.as_array() else {
        return Err("This plugin bundle has an unreadable assets list.".to_owned());
    };
    let mut assets = Vec::with_capacity(items.len());
    for item in items {
        let Some(text) = item.as_str() else {
            return Err("This plugin bundle has an unreadable assets list.".to_owned());
        };
        assets.push(text.to_owned());
    }
    Ok(Some(assets))
}

fn parse_string_list(input: &Value) -> Option<Vec<String>> {
    let items = input.as_array()?;
    items
        .iter()
        .map(|item| item.as_str().map(str::to_owned))
        .collect()
}

fn parse_configuration(input: Option<&Value>) -> Result<Option<PluginConfiguration>, String> {
    let Some(input) = input else {
        return Ok(None);
    };
    if !super::configuration::is_configuration(input) {
        return Err(
            "This plugin bundle has an invalid configuration: only string, number, boolean and string-array properties are supported."
                .to_owned(),
        );
    }
    let object = input
        .as_object()
        .expect("validated configuration is an object");
    Ok(super::configuration::parse_configuration(object))
}

fn parse_runtime(input: Option<&Value>) -> Result<Option<ManifestRuntime>, String> {
    let Some(input) = input else {
        return Ok(None);
    };
    let invalid = || {
        "This plugin bundle has an invalid runtime: python must be a version constraint and dependencies a list of package specs."
            .to_owned()
    };
    let Some(object) = input.as_object() else {
        return Err(invalid());
    };
    let python = match object.get("python") {
        None => None,
        Some(value) => Some(value.as_str().ok_or_else(invalid)?.to_owned()),
    };
    let dependencies = match object.get("dependencies") {
        None => None,
        Some(value) => Some(parse_string_list(value).ok_or_else(invalid)?),
    };
    Ok(Some(ManifestRuntime {
        python,
        dependencies,
    }))
}

/// 宽松读取运行时：结构非法时当作未声明。
pub fn runtime_of(input: Option<&Value>) -> Option<ManifestRuntime> {
    parse_runtime(input).ok().flatten()
}

fn parse_requires(
    input: Option<&Value>,
    vulkara_version: Option<&str>,
) -> Result<Option<ManifestRequires>, String> {
    let Some(input) = input else {
        return Ok(None);
    };
    let Some(object) = input.as_object() else {
        return Err("This plugin bundle has unreadable requirements.".to_owned());
    };
    let required = match object.get("vulkara") {
        None => None,
        Some(value) => match value.as_str() {
            Some(text) => Some(text.to_owned()),
            None => {
                return Err("This plugin bundle requires an unreadable Vulkara version.".to_owned());
            }
        },
    };
    if let (Some(required), Some(current)) = (required.as_deref(), vulkara_version) {
        let minimum = required.trim_start_matches(['^', '~', '>', '=', 'v', ' ', '\t', '\n']);
        if compare_versions(current, minimum) == Ordering::Less {
            return Err(format!(
                "This plugin needs Vulkara >= {minimum}; this app is {current}."
            ));
        }
    }
    Ok(Some(ManifestRequires { vulkara: required }))
}

fn parse_files(input: Option<&Value>) -> Result<Option<Vec<ManifestFile>>, String> {
    let Some(input) = input else {
        return Ok(None);
    };
    let Some(items) = input.as_array() else {
        return Err("This plugin bundle has an unreadable manifest.".to_owned());
    };
    let mut files = Vec::with_capacity(items.len());
    for item in items {
        let Some(object) = item.as_object() else {
            return Err("This plugin bundle has an unreadable manifest.".to_owned());
        };
        let path = value_text(object.get("path"));
        let sha256 = value_text(object.get("sha256"));
        let (Some(path), Some(sha256)) = (path, sha256) else {
            return Err("This plugin bundle has an unreadable manifest.".to_owned());
        };
        files.push(ManifestFile { path, sha256 });
    }
    Ok(Some(files))
}

/// 安装时严格解析包内 `METAINF` 清单。
pub fn parse_bundle_manifest(
    entries: &[archive::Entry],
    vulkara_version: Option<&str>,
) -> Result<Manifest, String> {
    let find = |path: &str| entries.iter().find(|entry| entry.path == path);
    let Some(metainf) = find("METAINF") else {
        return Err("This is not a plugin bundle: METAINF is missing.".to_owned());
    };
    let parsed: Value = serde_json::from_slice(&metainf.bytes)
        .map_err(|_| "This plugin bundle has an unreadable manifest.".to_owned())?;
    let Some(object) = parsed.as_object() else {
        return Err("This plugin bundle has an unreadable manifest.".to_owned());
    };
    let id = value_text(object.get("id"));
    let version = value_text(object.get("version"));
    let api_version = object.get("apiVersion").and_then(Value::as_f64);
    let (Some(id), Some(version), Some(api_version)) = (id, version, api_version) else {
        return Err("This plugin bundle has an unreadable manifest.".to_owned());
    };

    let declared = declared_entries(&parsed);
    let has_file = |path: &str| find(path).is_some();
    let entry = resolve_entries(&declared, &has_file)?;
    let display = parse_display(object.get("display"))?;
    let skills = parse_skills(object.get("skills"), Some(&has_file))?;
    let assets = parse_assets(object.get("assets"))?;
    let configuration = parse_configuration(object.get("configuration"))?;
    let runtime = parse_runtime(object.get("runtime"))?;
    let requires = parse_requires(object.get("requires"), vulkara_version)?;
    let externals = match object.get("externals") {
        None => None,
        Some(value) => Some(
            parse_string_list(value)
                .ok_or_else(|| "This plugin bundle has an unreadable manifest.".to_owned())?,
        ),
    };
    let files = parse_files(object.get("files"))?;

    Ok(Manifest {
        api_version,
        id,
        version,
        entry,
        requires,
        externals,
        display,
        skills,
        assets,
        runtime,
        files,
        configuration,
    })
}

/// 解析安装目录内 `METAINF` 的 JSON；解析失败返回原始错误文本。
pub fn read_manifest_json(directory: &std::path::Path) -> Result<Value, String> {
    let path = directory.join("METAINF");
    let bytes = std::fs::read(&path).map_err(|error| format!("METAINF is missing: {error}"))?;
    let value: Value =
        serde_json::from_slice(&bytes).map_err(|error| format!("unreadable METAINF: {error}"))?;
    if !value.is_object() {
        return Err("unreadable METAINF: manifest is not an object".to_owned());
    }
    Ok(value)
}

/// 宽松读取运行时（供目录扫描使用）。
pub fn runtime_from_manifest(manifest: &Value) -> Option<ManifestRuntime> {
    runtime_of(manifest.get("runtime"))
}

/// 从清单 JSON 读取浏览器卡片信息；`display` 缺失或字段不完整时返回 `None`。
pub fn display_of(manifest: &Value) -> Option<PluginDisplay> {
    let display = manifest.get("display")?.as_object()?;
    let name = display.get("name")?.as_str()?.to_owned();
    let description = display.get("description")?.as_str()?.to_owned();
    let skills = skills_of(display.get("skills")).or_else(|| skills_of(manifest.get("skills")));
    let tools = display
        .get("tools")
        .and_then(Value::as_array)
        .and_then(|items| {
            items
                .iter()
                .map(|item| item.as_str().map(str::to_owned))
                .collect::<Option<Vec<_>>>()
        });
    let category = display
        .get("category")
        .and_then(Value::as_str)
        .and_then(Category::from_id);
    Some(PluginDisplay {
        name,
        description,
        author: text(display.get("author")),
        repository: text(display.get("repository")),
        category,
        icon: text(display.get("icon")),
        skills,
        tools,
    })
}

fn text(value: Option<&Value>) -> Option<String> {
    value
        .and_then(Value::as_str)
        .filter(|text| !text.trim().is_empty())
        .map(str::to_owned)
}

fn skills_of(input: Option<&Value>) -> Option<Vec<SkillBrief>> {
    let items = input?.as_array()?;
    let skills: Vec<SkillBrief> = items
        .iter()
        .filter_map(|item| {
            let skill = item.as_object()?;
            let id = skill.get("id")?.as_str()?.to_owned();
            let name = skill.get("name")?.as_str()?.to_owned();
            let description = skill.get("description")?.as_str()?.to_owned();
            Some(SkillBrief {
                id,
                name,
                description,
                icon: text(skill.get("icon")),
            })
        })
        .collect();
    (!skills.is_empty()).then_some(skills)
}

/// 读取归档条目里的 README 正文；空文件视为未提供。
pub fn readme_of(entries: &[archive::Entry]) -> Option<String> {
    let readme = entries
        .iter()
        .find(|entry| entry.path == "README.md")
        .and_then(|entry| std::str::from_utf8(&entry.bytes).ok())?
        .trim();
    (!readme.is_empty()).then(|| readme.to_owned())
}

/// 宽松校验配置：合法时返回配置声明。
pub fn configuration_from_manifest(manifest: &Value) -> Option<PluginConfiguration> {
    let input = manifest.get("configuration")?;
    if !super::configuration::is_configuration(input) {
        return None;
    }
    parse_configuration(Some(input)).ok().flatten()
}

/// 校验清单里声明的属性类型；内部使用，暴露给配置模块的默认值校验。
pub fn check_property_default(property: &ConfigurationProperty) -> bool {
    property
        .default
        .as_ref()
        .map_or(true, |value| validate_property_value(property, value))
}

/// 版本排序：两边都能按 semver 解析时按 semver，否则退回字节序。
pub fn compare_versions(left: &str, right: &str) -> Ordering {
    semver(left, right).unwrap_or_else(|| left.cmp(right))
}

struct Semver<'a> {
    core: [u64; 3],
    prerelease: Option<Vec<&'a str>>,
}

fn parse_semver(input: &str) -> Option<Semver<'_>> {
    let input = input.strip_prefix('v').unwrap_or(input);
    let without_build = input.split('+').next().unwrap_or(input);
    let (core, prerelease) = match without_build.split_once('-') {
        Some((core, pre)) => {
            let identifiers = pre.split('.').collect::<Vec<_>>();
            if identifiers.iter().any(|item| item.is_empty()) {
                return None;
            }
            (core, Some(identifiers))
        }
        None => (without_build, None),
    };
    let parts = core.split('.').collect::<Vec<_>>();
    if parts.len() != 3 {
        return None;
    }
    let mut numbers = [0u64; 3];
    for (index, part) in parts.into_iter().enumerate() {
        if part.is_empty() || !part.chars().all(|ch| ch.is_ascii_digit()) {
            return None;
        }
        numbers[index] = part.parse().ok()?;
    }
    Some(Semver {
        core: numbers,
        prerelease,
    })
}

fn compare_prerelease(left: Option<&[&str]>, right: Option<&[&str]>) -> Ordering {
    match (left, right) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Greater,
        (Some(_), None) => Ordering::Less,
        (Some(left), Some(right)) => {
            for (a, b) in left.iter().zip(right.iter()) {
                let a_digits = !a.is_empty() && a.chars().all(|ch| ch.is_ascii_digit());
                let b_digits = !b.is_empty() && b.chars().all(|ch| ch.is_ascii_digit());
                let ordered = match (a_digits, b_digits) {
                    (true, true) => a
                        .parse::<u64>()
                        .ok()
                        .cmp(&b.parse::<u64>().ok())
                        .then_with(|| a.cmp(b)),
                    (true, false) => Ordering::Less,
                    (false, true) => Ordering::Greater,
                    (false, false) => a.cmp(b),
                };
                if ordered != Ordering::Equal {
                    return ordered;
                }
            }
            left.len().cmp(&right.len())
        }
    }
}

fn semver(left: &str, right: &str) -> Option<Ordering> {
    let a = parse_semver(left)?;
    let b = parse_semver(right)?;
    let core = a.core.cmp(&b.core);
    if core != Ordering::Equal {
        return Some(core);
    }
    Some(compare_prerelease(
        a.prerelease.as_deref(),
        b.prerelease.as_deref(),
    ))
}
