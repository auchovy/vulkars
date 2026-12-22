// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 探索市场的目录模型与纯逻辑（对应 `packages/app/src/explore/catalog.ts`、`route.tsx`、`skills.tsx`）。
//!
//! 插件、技能与市场条目共用 `protocol::plugin` 的 vkx 类型；这里只保留界面投影与展示辅助。

use protocol::id::PluginId;

pub use protocol::plugin::{
    Category, ManifestRuntime, PluginDisplay, PluginFeatures, PluginInfo, PluginLocalVersion,
    PluginSource, PluginState, SkillBrief,
};

/// 客户端定义的插件/技能分类，顺序即市场的展示顺序。
pub const CATEGORIES: [Category; 5] = Category::ALL;

pub fn category_label(category: Category) -> &'static str {
    match category {
        Category::Automation => "自动化",
        Category::Productivity => "效率",
        Category::Design => "设计",
        Category::DeveloperTools => "开发者工具",
        Category::Data => "数据",
    }
}

pub fn category_of(input: Option<&str>) -> Option<Category> {
    input.and_then(Category::from_id)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Bundle {
    pub file: String,
    pub format: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CatalogPlugin {
    pub id: String,
    pub name: String,
    pub category: Option<Category>,
    pub author: String,
    pub description: String,
    pub icon: Option<String>,
    pub details: Option<String>,
    pub package: String,
    pub repository: String,
    pub integrated: bool,
    pub bundle: Option<Bundle>,
    pub version: Option<String>,
    pub versions: Vec<PluginLocalVersion>,
    pub tools: Vec<String>,
    pub mcp_servers: Vec<String>,
    pub skills: Vec<SkillBrief>,
    pub runtime: Option<ManifestRuntime>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CatalogSkill {
    pub id: String,
    pub title: String,
    pub description: String,
    pub icon: Option<String>,
    pub category: Option<Category>,
    pub instructions: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstalledSkill {
    pub id: String,
    pub name: String,
    pub description: String,
    pub icon: Option<String>,
    pub category: Option<Category>,
    pub content: String,
    pub path: String,
    pub plugin: Option<String>,
    pub autoinvoke: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SkillDraft {
    pub id: String,
    pub name: String,
    pub description: String,
    pub instructions: String,
    pub icon: Option<String>,
    pub category: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExploreSection {
    Plugins,
    Skills,
}

impl ExploreSection {
    pub fn from_route(section: Option<&str>) -> Self {
        match section {
            Some("skills") => Self::Skills,
            _ => Self::Plugins,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::Plugins => "plugins",
            Self::Skills => "skills",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Plugins => "插件",
            Self::Skills => "技能",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Plugins => "连接插件，为 Vulkara 增加更多工作流与协作能力",
            Self::Skills => "SKILL.md 指令，模型可按需加载",
        }
    }

    pub fn search_placeholder(self) -> &'static str {
        match self {
            Self::Plugins => "搜索插件",
            Self::Skills => "搜索技能",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum ExploreItem {
    Plugin(PluginInfo),
    Skill(InstalledSkill),
    CatalogPlugin(CatalogPlugin),
    CatalogSkill(CatalogSkill),
}

pub fn plugin_label(plugin: &PluginInfo) -> String {
    if let Some(display) = &plugin.display {
        return display.name.clone();
    }

    if let Some(id) = &plugin.id {
        if !id.is_empty() {
            return id.to_string();
        }
    }

    match &plugin.source {
        PluginSource::Package { target, .. } => target.clone(),
        PluginSource::Local { path, .. } => path.clone(),
        PluginSource::Sdk => "sdk".to_string(),
        PluginSource::Builtin => "builtin".to_string(),
    }
}

pub fn is_builtin_skill(path: &str) -> bool {
    path.starts_with("skill://") || path.starts_with("/builtin/")
}

/// 只返回比已安装版本更新的目录项：安装版本必须出现在 newest-first 版本列表中且不在首位。
pub fn update_of<'a>(
    entry: Option<&'a CatalogPlugin>,
    installed: Option<&str>,
) -> Option<&'a CatalogPlugin> {
    let entry = entry?;
    let installed = installed?;
    let index = entry
        .versions
        .iter()
        .position(|version| version.version == installed)?;

    (index > 0).then_some(entry)
}

/// 每个条目一个稳定的颜色桶，用于没有自带图标的卡片。
pub fn tone_of(id: &str) -> usize {
    let hash = id
        .chars()
        .fold(0i64, |hash, ch| (hash * 31 + ch as i64) % 997);

    (hash % 8) as usize
}

pub fn filter_installed_plugins(plugins: &[PluginInfo]) -> Vec<PluginInfo> {
    plugins
        .iter()
        .filter(|plugin| {
            if plugin.source.kind() == "builtin" {
                return plugin.display.is_some();
            }

            !matches!(plugin.state, PluginState::Failed { .. })
        })
        .cloned()
        .collect()
}

pub fn own_skills(skills: &[InstalledSkill], plugins: &[PluginInfo]) -> Vec<InstalledSkill> {
    let contributed = plugins
        .iter()
        .filter_map(|plugin| plugin.id.as_ref().map(|id| id.to_string()))
        .collect::<std::collections::HashSet<_>>();

    skills
        .iter()
        .filter(|skill| {
            skill
                .plugin
                .as_ref()
                .map_or(true, |plugin| !contributed.contains(plugin))
        })
        .cloned()
        .collect()
}

pub fn discoverable_skills(
    skills_loaded: bool,
    installed_skills: &[InstalledSkill],
    catalog_skills: &[CatalogSkill],
) -> Vec<CatalogSkill> {
    if !skills_loaded {
        return Vec::new();
    }

    let known = installed_skills
        .iter()
        .map(|skill| skill.id.as_str())
        .collect::<std::collections::HashSet<_>>();

    catalog_skills
        .iter()
        .filter(|entry| !known.contains(entry.id.as_str()))
        .cloned()
        .collect()
}

/// 服务端返回 404/not found 时，旧版本不支持该能力。
pub fn is_supported_error(message: &str) -> bool {
    let lower = message.to_lowercase();

    if lower.contains("not found") {
        return true;
    }

    let bytes = lower.as_bytes();
    bytes.windows(3).any(|window| window == b"404")
        && lower.match_indices("404").any(|(index, _)| {
            let before = index == 0 || !bytes[index - 1].is_ascii_alphanumeric();
            let after = index + 3 == bytes.len() || !bytes[index + 3].is_ascii_alphanumeric();
            before && after
        })
}

pub fn install_error_message(message: &str) -> String {
    if is_supported_error(message) {
        return "当前版本不支持该功能，请更新 Vulkara 后重试。".to_string();
    }

    if message.trim().is_empty() {
        return "安装失败，请重试。".to_string();
    }

    message.to_string()
}

pub fn trim_directory(directory: &str) -> String {
    directory
        .trim_end_matches(|ch| ch == '/' || ch == '\\')
        .to_string()
}

pub fn install_skill_path(directory: &str, id: &str) -> String {
    format!("{}/.vulkara/skill/{id}/SKILL.md", trim_directory(directory))
}

pub fn remove_skill_backup_path(path: &str) -> String {
    format!("{path}.disabled")
}

fn json_quote(value: &str) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| "\"\"".to_string())
}

pub fn compose_skill(input: &SkillDraft) -> String {
    let body = if input.instructions.trim().is_empty() {
        format!("# {}\n\n{}", input.name, input.description)
    } else {
        input.instructions.trim().to_string()
    };

    let mut lines = vec![
        "---".to_string(),
        format!("name: {}", json_quote(&input.name)),
    ];

    if let Some(category) = input.category.as_deref() {
        if !category.is_empty() {
            lines.push(format!("category: {category}"));
        }
    }

    lines.push(format!("description: {}", json_quote(&input.description)));

    if let Some(icon) = input.icon.as_deref() {
        if !icon.is_empty() {
            lines.push(format!("icon: {}", json_quote(icon)));
        }
    }

    lines.push("---".to_string());
    lines.push(String::new());
    lines.push(body);
    lines.push(String::new());
    lines.join("\n")
}

/// 重写 frontmatter 里的 `metadata.vulkara/autoinvoke`，其余字节保持不变。
pub fn with_autoinvoke(text: &str, enabled: bool) -> Result<String, String> {
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let value = if enabled { "true" } else { "false" };

    let Some(open_end) = frontmatter_open_end(text) else {
        return Ok(format!(
            "---{eol}metadata:{eol}  vulkara/autoinvoke: {value}{eol}---{eol}{text}"
        ));
    };

    let rest = &text[open_end..];
    let Some((frontmatter_end, close_start, close_end)) = frontmatter_close(rest) else {
        return Ok(format!(
            "---{eol}metadata:{eol}  vulkara/autoinvoke: {value}{eol}---{eol}{text}"
        ));
    };

    let open = &text[..open_end];
    let frontmatter = &rest[..frontmatter_end];
    let close = &rest[close_start..close_end];
    let trailing = &rest[close_end..];
    let mut lines = split_lines(frontmatter);

    let metadata = lines.iter().position(|line| is_metadata_line(line));

    if metadata.is_none() && lines.iter().any(|line| is_metadata_key(line)) {
        return Err("unsupported frontmatter".to_string());
    }

    match metadata {
        None => {
            lines.push("metadata:".to_string());
            lines.push(format!("  vulkara/autoinvoke: {value}"));
        }
        Some(index) => {
            let end = lines
                .iter()
                .enumerate()
                .skip(index + 1)
                .find(|(_, line)| !line.trim().is_empty() && !line.starts_with([' ', '\t']))
                .map(|(index, _)| index)
                .unwrap_or(lines.len());
            let existing = (index + 1..end).find(|&line_index| {
                let line = &lines[line_index];
                let indent = leading_whitespace(line);
                !indent.is_empty()
                    && line[indent.len()..].starts_with("vulkara/autoinvoke")
                    && line[indent.len() + "vulkara/autoinvoke".len()..]
                        .trim_start_matches([' ', '\t'])
                        .starts_with(':')
            });

            if let Some(existing) = existing {
                let indent = leading_whitespace(&lines[existing]).to_string();
                lines[existing] = format!("{indent}vulkara/autoinvoke: {value}");
            } else {
                let indent = lines
                    .iter()
                    .skip(index + 1)
                    .take(end.saturating_sub(index + 1))
                    .find(|line| !line.trim().is_empty())
                    .and_then(|line| {
                        let indent = leading_whitespace(line);
                        (!indent.is_empty()).then(|| indent.to_string())
                    })
                    .unwrap_or_else(|| "  ".to_string());

                lines.insert(index + 1, format!("{indent}vulkara/autoinvoke: {value}"));
            }
        }
    }

    let rewritten = lines.join(eol);

    Ok(format!("{open}{rewritten}{close}{trailing}"))
}

fn frontmatter_open_end(text: &str) -> Option<usize> {
    if !text.starts_with("---") {
        return None;
    }

    let line_end = text.find('\n')?;
    let line = text[..line_end].trim_end_matches('\r');
    if !line.starts_with("---") || !line[3..].chars().all(|ch| ch == ' ' || ch == '\t') {
        return None;
    }

    Some(line_end + 1)
}

fn frontmatter_close(rest: &str) -> Option<(usize, usize, usize)> {
    let mut line_start = 0usize;

    loop {
        let line_end = rest[line_start..]
            .find('\n')
            .map(|offset| line_start + offset)
            .unwrap_or(rest.len());
        let raw_line = &rest[line_start..line_end];
        let line = raw_line.trim_end_matches('\r');

        if line.starts_with("---") && line[3..].chars().all(|ch| ch == ' ' || ch == '\t') {
            let next = if line_end < rest.len() {
                line_end + 1
            } else {
                line_end
            };
            let close_start = if line_start >= 2 && &rest[line_start - 2..line_start] == "\r\n" {
                line_start - 2
            } else if line_start >= 1 && &rest[line_start - 1..line_start] == "\n" {
                line_start - 1
            } else {
                line_start
            };

            return Some((close_start, close_start, next));
        }

        if line_end >= rest.len() {
            return None;
        }

        line_start = line_end + 1;
    }
}

fn split_lines(frontmatter: &str) -> Vec<String> {
    let mut lines = Vec::new();
    let mut rest = frontmatter;

    loop {
        if let Some(index) = rest.find('\n') {
            let line = rest[..index].trim_end_matches('\r');
            lines.push(line.to_string());
            rest = &rest[index + 1..];
        } else {
            lines.push(rest.trim_end_matches('\r').to_string());
            break;
        }
    }

    lines
}

fn is_metadata_line(line: &str) -> bool {
    let Some(rest) = line.strip_prefix("metadata") else {
        return false;
    };
    let rest = rest.trim_start_matches([' ', '\t']);
    let Some(rest) = rest.strip_prefix(':') else {
        return false;
    };
    let rest = rest.trim_start_matches([' ', '\t']);
    rest.is_empty() || rest.starts_with('#')
}

fn is_metadata_key(line: &str) -> bool {
    let Some(rest) = line.strip_prefix("metadata") else {
        return false;
    };
    let rest = rest.trim_start_matches([' ', '\t']);
    rest.starts_with(':')
}

fn leading_whitespace(line: &str) -> &str {
    let end = line
        .char_indices()
        .find(|(_, ch)| *ch != ' ' && *ch != '\t')
        .map(|(index, _)| index)
        .unwrap_or(line.len());

    &line[..end]
}

pub fn item_id(item: &ExploreItem) -> String {
    match item {
        ExploreItem::Plugin(plugin) => plugin
            .id
            .as_ref()
            .filter(|id| !id.is_empty())
            .map(ToString::to_string)
            .unwrap_or_else(|| plugin_label(plugin)),
        ExploreItem::Skill(skill) => skill.id.clone(),
        ExploreItem::CatalogPlugin(entry) => entry.id.clone(),
        ExploreItem::CatalogSkill(entry) => entry.id.clone(),
    }
}

pub fn item_section(item: &ExploreItem) -> ExploreSection {
    match item {
        ExploreItem::Plugin(_) | ExploreItem::CatalogPlugin(_) => ExploreSection::Plugins,
        ExploreItem::Skill(_) | ExploreItem::CatalogSkill(_) => ExploreSection::Skills,
    }
}

pub fn item_text(item: &ExploreItem) -> String {
    match item {
        ExploreItem::Plugin(plugin) => format!(
            "{}\n{}\n{}",
            plugin_label(plugin),
            plugin
                .display
                .as_ref()
                .map_or("", |display| display.description.as_str()),
            plugin.id.as_deref().unwrap_or("")
        ),
        ExploreItem::Skill(skill) => {
            format!("{}\n{}\n{}", skill.name, skill.description, skill.id)
        }
        ExploreItem::CatalogPlugin(entry) => {
            format!(
                "{}\n{}\n{}\n{}",
                entry.name, entry.description, entry.package, entry.author
            )
        }
        ExploreItem::CatalogSkill(entry) => {
            format!("{}\n{}\n{}", entry.title, entry.description, entry.id)
        }
    }
}

pub fn item_matches_query(item: &ExploreItem, needle: &str) -> bool {
    needle.is_empty() || item_text(item).to_lowercase().contains(needle)
}

fn item_source(item: &ExploreItem) -> (&str, &'static str) {
    match item {
        ExploreItem::Plugin(plugin) => match plugin.source.kind() {
            "builtin" => ("builtin", "内置"),
            "package" => ("package", "包"),
            "local" | "project" => ("local", "本地"),
            "sdk" => ("sdk", "SDK"),
            _ => ("local", "本地"),
        },
        ExploreItem::Skill(skill) => {
            if is_builtin_skill(&skill.path) {
                ("builtin", "内置")
            } else {
                ("local", "本地")
            }
        }
        ExploreItem::CatalogPlugin(_) | ExploreItem::CatalogSkill(_) => ("available", "可安装"),
    }
}

fn category_of_item<'a>(item: &ExploreItem, plugins: &'a [PluginInfo]) -> Option<Category> {
    match item {
        ExploreItem::Plugin(plugin) => plugin.display.as_ref().and_then(|display| display.category),
        ExploreItem::CatalogPlugin(entry) => entry.category,
        ExploreItem::Skill(skill) => skill.category.or_else(|| {
            let plugin_id = skill.plugin.as_deref()?;
            plugins
                .iter()
                .find(|candidate| candidate.id.as_deref() == Some(plugin_id))
                .and_then(|plugin| plugin.display.as_ref())
                .and_then(|display| display.category)
        }),
        ExploreItem::CatalogSkill(entry) => entry.category,
    }
}

pub fn update_for_plugin<'a>(
    plugin: &PluginInfo,
    catalog_by_id: &'a std::collections::HashMap<String, &'a CatalogPlugin>,
) -> Option<&'a CatalogPlugin> {
    if plugin.source.kind() != "local" {
        return None;
    }

    let id = plugin.id.as_deref()?;
    update_of(
        catalog_by_id.get(id).copied(),
        plugin.source.local_version(),
    )
}

pub fn item_detail(
    section: ExploreSection,
    target: &str,
    installed_plugins: &[PluginInfo],
    installed_skills: &[InstalledSkill],
    catalog_plugins: &[CatalogPlugin],
    catalog_skills: &[CatalogSkill],
) -> Option<ExploreItem> {
    match section {
        ExploreSection::Plugins => {
            if let Some(plugin) = installed_plugins.iter().find(|plugin| {
                plugin
                    .id
                    .as_deref()
                    .filter(|id| !id.is_empty())
                    .unwrap_or("")
                    == target
                    || plugin_label(plugin) == target
            }) {
                return Some(ExploreItem::Plugin(plugin.clone()));
            }

            catalog_plugins
                .iter()
                .find(|entry| entry.id == target)
                .cloned()
                .map(ExploreItem::CatalogPlugin)
        }
        ExploreSection::Skills => {
            if let Some(skill) = installed_skills.iter().find(|skill| skill.id == target) {
                return Some(ExploreItem::Skill(skill.clone()));
            }

            catalog_skills
                .iter()
                .find(|entry| entry.id == target)
                .cloned()
                .map(ExploreItem::CatalogSkill)
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct MarketEntry {
    pub key: String,
    pub id: String,
    pub section: ExploreSection,
    pub name: String,
    pub description: String,
    pub badge: Option<String>,
    pub failed: bool,
    pub tone: usize,
    pub source_kind: String,
    pub source_label: String,
    pub label: String,
    pub install_label: Option<String>,
    pub item: ExploreItem,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MarketSection {
    pub key: String,
    pub title: String,
    pub entries: Vec<MarketEntry>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MarketGroup {
    pub key: String,
    pub title: String,
    pub sections: Vec<MarketSection>,
}

fn market_entry(
    item: &ExploreItem,
    _plugins: &[PluginInfo],
    catalog_plugins: &[CatalogPlugin],
) -> MarketEntry {
    let id = item_id(item);
    let source = item_source(item);
    let base_tone = tone_of(&id);
    let kind = match item {
        ExploreItem::Plugin(_) => "plugin",
        ExploreItem::Skill(_) => "skill",
        ExploreItem::CatalogPlugin(_) => "catalog-plugin",
        ExploreItem::CatalogSkill(_) => "catalog-skill",
    };

    match item {
        ExploreItem::Plugin(plugin) => {
            let name = plugin_label(plugin);
            let failed = matches!(plugin.state, PluginState::Failed { .. });
            let catalog_by_id = catalog_plugins
                .iter()
                .map(|entry| (entry.id.clone(), entry))
                .collect::<std::collections::HashMap<_, _>>();
            let update = update_for_plugin(plugin, &catalog_by_id);
            let description = if failed {
                "插件加载失败，打开卡片可查看原因。".to_string()
            } else {
                plugin
                    .display
                    .as_ref()
                    .map_or_else(String::new, |display| display.description.clone())
            };

            MarketEntry {
                key: format!("{kind}:{id}"),
                id,
                section: ExploreSection::Plugins,
                name: name.clone(),
                description,
                badge: update.map(|_| "有更新".to_string()),
                failed,
                tone: base_tone,
                source_kind: source.0.to_string(),
                source_label: source.1.to_string(),
                label: if update.is_some() {
                    format!("{name}（来源：{}），有更新", source.1)
                } else {
                    format!("{name}（来源：{}），已安装", source.1)
                },
                install_label: None,
                item: item.clone(),
            }
        }
        ExploreItem::Skill(skill) => {
            let builtin = is_builtin_skill(&skill.path);
            let name = skill.name.clone();
            let description = skill.description.clone();

            MarketEntry {
                key: format!("{kind}:{id}"),
                id,
                section: ExploreSection::Skills,
                name: name.clone(),
                description: description.clone(),
                badge: builtin.then(|| "内置".to_string()),
                failed: false,
                tone: tone_of(&format!("{name}\n{description}")),
                source_kind: source.0.to_string(),
                source_label: source.1.to_string(),
                label: format!("{name}（来源：{}），已安装", source.1),
                install_label: None,
                item: item.clone(),
            }
        }
        ExploreItem::CatalogPlugin(entry) => {
            let name = entry.name.clone();

            MarketEntry {
                key: format!("{kind}:{id}"),
                id,
                section: ExploreSection::Plugins,
                name: name.clone(),
                description: entry.description.clone(),
                badge: None,
                failed: false,
                tone: base_tone,
                source_kind: source.0.to_string(),
                source_label: source.1.to_string(),
                label: format!("{name}（来源：{}），未安装", source.1),
                install_label: Some(format!("安装 {name}")),
                item: item.clone(),
            }
        }
        ExploreItem::CatalogSkill(entry) => {
            let name = entry.title.clone();
            let description = entry.description.clone();

            MarketEntry {
                key: format!("{kind}:{id}"),
                id,
                section: ExploreSection::Skills,
                name: name.clone(),
                description: description.clone(),
                badge: None,
                failed: false,
                tone: tone_of(&format!("{name}\n{description}")),
                source_kind: source.0.to_string(),
                source_label: source.1.to_string(),
                label: format!("{name}（来源：{}），未安装", source.1),
                install_label: Some(format!("安装 {name}")),
                item: item.clone(),
            }
        }
    }
}

fn sections_of(
    items: &[ExploreItem],
    plugins: &[PluginInfo],
    catalog_plugins: &[CatalogPlugin],
) -> Vec<MarketSection> {
    let mut sections = Vec::new();

    for category in CATEGORIES
        .into_iter()
        .map(Some)
        .chain(std::iter::once(None))
    {
        let group = items
            .iter()
            .filter(|item| category_of_item(item, plugins) == category)
            .map(|item| market_entry(item, plugins, catalog_plugins))
            .collect::<Vec<_>>();

        if group.is_empty() {
            continue;
        }

        sections.push(MarketSection {
            key: category.map_or_else(|| "other".to_string(), |category| category.id().to_string()),
            title: category.map_or("其他", category_label).to_string(),
            entries: group,
        });
    }

    sections
}

/// 与 ExplorePage 的 `groups` 计算保持一致：先筛出已安装与可安装条目，再按分区和分类分组。
pub fn explore_groups(
    section: ExploreSection,
    installed_plugins: &[PluginInfo],
    installed_skills: &[InstalledSkill],
    skills_loaded: bool,
    catalog_plugins: &[CatalogPlugin],
    catalog_skills: &[CatalogSkill],
    query: &str,
) -> Vec<MarketGroup> {
    let plugins = filter_installed_plugins(installed_plugins);
    let known_skills = own_skills(installed_skills, &plugins);
    let installed_ids = plugins
        .iter()
        .filter_map(|plugin| plugin.id.as_ref().map(|id| id.to_string()))
        .collect::<std::collections::HashSet<_>>();
    let needle = query.trim().to_lowercase();

    let installed_items = plugins
        .iter()
        .cloned()
        .map(ExploreItem::Plugin)
        .chain(known_skills.iter().cloned().map(ExploreItem::Skill))
        .collect::<Vec<_>>();
    let available_items = catalog_plugins
        .iter()
        .filter(|entry| !installed_ids.contains(&entry.id))
        .cloned()
        .map(ExploreItem::CatalogPlugin)
        .chain(
            discoverable_skills(skills_loaded, installed_skills, catalog_skills)
                .into_iter()
                .map(ExploreItem::CatalogSkill),
        )
        .collect::<Vec<_>>();

    let matches = |item: &ExploreItem| {
        item_section(item) == section && item_matches_query(item, needle.as_str())
    };
    let installed_matches = installed_items
        .iter()
        .filter(|item| matches(item))
        .cloned()
        .collect::<Vec<_>>();
    let available_matches = available_items
        .iter()
        .filter(|item| matches(item))
        .cloned()
        .collect::<Vec<_>>();

    match section {
        ExploreSection::Plugins => [
            (
                "installed",
                "已安装",
                "plugin:installed",
                &installed_matches,
            ),
            (
                "available",
                "可安装",
                "plugin:available",
                &available_matches,
            ),
        ]
        .into_iter()
        .filter_map(|(shelf, title, key, items)| {
            let shelf_items = items
                .iter()
                .filter(|item| match shelf {
                    "installed" => matches!(item, ExploreItem::Plugin(_)),
                    _ => matches!(item, ExploreItem::CatalogPlugin(_)),
                })
                .cloned()
                .collect::<Vec<_>>();
            let sections = sections_of(&shelf_items, &plugins, catalog_plugins);

            if sections.is_empty() {
                return None;
            }

            Some(MarketGroup {
                key: key.to_string(),
                title: title.to_string(),
                sections,
            })
        })
        .collect(),
        ExploreSection::Skills => [
            ("installed", "已安装", "skill:installed", &installed_matches),
            ("available", "可安装", "skill:available", &available_matches),
        ]
        .into_iter()
        .filter_map(|(shelf, title, key, items)| {
            let group: Vec<ExploreItem> = if shelf == "installed" {
                let skills = items
                    .iter()
                    .filter(|item| matches!(item, ExploreItem::Skill(_)))
                    .cloned()
                    .collect::<Vec<_>>();

                skills
                    .iter()
                    .filter(|item| !is_builtin_item(item))
                    .cloned()
                    .chain(skills.iter().filter(|item| is_builtin_item(item)).cloned())
                    .collect()
            } else {
                items
                    .iter()
                    .filter(|item| matches!(item, ExploreItem::CatalogSkill(_)))
                    .cloned()
                    .collect()
            };

            if group.is_empty() {
                return None;
            }

            Some(MarketGroup {
                key: key.to_string(),
                title: title.to_string(),
                sections: sections_of(&group, &plugins, catalog_plugins),
            })
        })
        .collect(),
    }
}

pub fn is_builtin_item(item: &ExploreItem) -> bool {
    matches!(item, ExploreItem::Skill(skill) if is_builtin_skill(&skill.path))
}

pub fn detail_of(
    section: ExploreSection,
    target: &str,
    installed_plugins: &[PluginInfo],
    installed_skills: &[InstalledSkill],
    catalog_plugins: &[CatalogPlugin],
    catalog_skills: &[CatalogSkill],
) -> Option<ExploreItem> {
    let plugins = filter_installed_plugins(installed_plugins);
    let skill_known = own_skills(installed_skills, &plugins);
    item_detail(
        section,
        target,
        &plugins,
        &skill_known,
        catalog_plugins,
        catalog_skills,
    )
}

/// 演示数据：让 GPUI 屏幕在没有运行时的情况下也能呈现完整的市场分组。
pub fn demo_installed_plugins() -> Vec<PluginInfo> {
    vec![
        PluginInfo {
            id: Some(PluginId::new("vulkara.git")),
            source: PluginSource::Local {
                path: "~/.vulkara/vkx/vulkara.git".to_string(),
                version: Some("1.2.0".to_string()),
            },
            features: PluginFeatures::server(),
            state: PluginState::Active,
            display: Some(PluginDisplay {
                name: "Git 工作台".to_string(),
                description: "查看分支、差异与提交记录。".to_string(),
                author: Some("Vulkara".to_string()),
                repository: Some("https://example.test/vulkara-git".to_string()),
                category: Some(Category::DeveloperTools),
                icon: None,
                skills: Some(vec![SkillBrief {
                    id: "commit-message".to_string(),
                    name: "提交信息整理".to_string(),
                    description: "根据差异生成清晰的提交信息。".to_string(),
                    icon: None,
                }]),
                tools: Some(vec!["git_status".to_string(), "git_diff".to_string()]),
            }),
            details: None,
            runtime: None,
        },
        PluginInfo {
            id: Some(PluginId::new("vulkara.notes")),
            source: PluginSource::Package {
                target: "@vulkara/notes".to_string(),
                version: None,
                outdated: None,
                updating: None,
            },
            features: PluginFeatures::server(),
            state: PluginState::Active,
            display: Some(PluginDisplay {
                name: "知识笔记".to_string(),
                description: "把长对话整理为可检索的笔记。".to_string(),
                author: Some("Vulkara".to_string()),
                repository: Some("https://example.test/vulkara-notes".to_string()),
                category: Some(Category::Productivity),
                icon: None,
                skills: None,
                tools: Some(vec!["notes_search".to_string()]),
            }),
            details: None,
            runtime: None,
        },
    ]
}

pub fn demo_installed_skills() -> Vec<InstalledSkill> {
    vec![
        InstalledSkill {
            id: "release-notes".to_string(),
            name: "发布说明".to_string(),
            description: "按变更记录整理发布说明。".to_string(),
            icon: None,
            category: Some(Category::Productivity),
            content: "---\nname: \"发布说明\"\ndescription: \"按变更记录整理发布说明。\"\n---\n\n# 发布说明\n".to_string(),
            path: "~/.vulkara/skill/release-notes/SKILL.md".to_string(),
            plugin: None,
            autoinvoke: true,
        },
        InstalledSkill {
            id: "code-review".to_string(),
            name: "代码审查".to_string(),
            description: "从风险、可读性和测试覆盖角度审查改动。".to_string(),
            icon: None,
            category: Some(Category::DeveloperTools),
            content: "---\nname: \"代码审查\"\ndescription: \"从风险、可读性和测试覆盖角度审查改动。\"\n---\n\n# 代码审查\n".to_string(),
            path: "skill://builtin/code-review/SKILL.md".to_string(),
            plugin: None,
            autoinvoke: true,
        },
    ]
}

pub fn demo_catalog_plugins() -> Vec<CatalogPlugin> {
    vec![
        CatalogPlugin {
            id: "vulkara.git".to_string(),
            name: "Git 工作台".to_string(),
            category: Some(Category::DeveloperTools),
            author: "Vulkara".to_string(),
            description: "查看分支、差异与提交记录。".to_string(),
            icon: None,
            details: Some("为当前工作区提供 Git 状态、差异与提交能力。".to_string()),
            package: "vulkara.git".to_string(),
            repository: "https://example.test/vulkara-git".to_string(),
            integrated: false,
            bundle: Some(Bundle {
                file: "vulkara.git-1.3.0.vkx".to_string(),
                format: "vkx".to_string(),
            }),
            version: Some("1.3.0".to_string()),
            versions: vec![
                PluginLocalVersion {
                    version: "1.3.0".to_string(),
                    file: "vulkara.git-1.3.0.vkx".to_string(),
                    url: None,
                    sha256: None,
                    size: None,
                },
                PluginLocalVersion {
                    version: "1.2.0".to_string(),
                    file: "vulkara.git-1.2.0.vkx".to_string(),
                    url: None,
                    sha256: None,
                    size: None,
                },
            ],
            tools: vec!["git_status".to_string(), "git_diff".to_string()],
            mcp_servers: Vec::new(),
            skills: vec![SkillBrief {
                id: "commit-message".to_string(),
                name: "提交信息整理".to_string(),
                description: "根据差异生成清晰的提交信息。".to_string(),
                icon: None,
            }],
            runtime: None,
        },
        CatalogPlugin {
            id: "acme.browser".to_string(),
            name: "浏览器助手".to_string(),
            category: Some(Category::Automation),
            author: "Acme".to_string(),
            description: "打开页面、提取内容并整理步骤。".to_string(),
            icon: None,
            details: Some("让模型读取当前页面并生成摘要。".to_string()),
            package: "@acme/browser".to_string(),
            repository: "https://example.test/acme-browser".to_string(),
            integrated: false,
            bundle: Some(Bundle {
                file: "acme.browser-0.4.0.vkx".to_string(),
                format: "vkx".to_string(),
            }),
            version: Some("0.4.0".to_string()),
            versions: vec![PluginLocalVersion {
                version: "0.4.0".to_string(),
                file: "acme.browser-0.4.0.vkx".to_string(),
                url: None,
                sha256: None,
                size: None,
            }],
            tools: vec!["browser_open".to_string()],
            mcp_servers: Vec::new(),
            skills: Vec::new(),
            runtime: None,
        },
    ]
}

pub fn demo_catalog_skills() -> Vec<CatalogSkill> {
    vec![CatalogSkill {
        id: "sql-review".to_string(),
        title: "SQL 审查".to_string(),
        description: "检查查询性能与潜在的全表扫描。".to_string(),
        icon: None,
        category: Some(Category::Data),
        instructions: "# SQL 审查\n\n检查执行计划、索引使用情况和潜在的性能问题。\n".to_string(),
    }]
}
