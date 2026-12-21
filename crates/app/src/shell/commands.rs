// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 命令注册表、快捷键与命令面板搜索模型（对应
//! `packages/app/src/shell/commands/command.tsx`、`palette.ts`、`search.ts`）。
//!
//! 这里只做纯逻辑：注册项过滤、快捷键解析与签名、键位表、命令面板条目
//! 的构造、匹配与排序。界面与执行分发由壳层驱动层接线。

use std::cmp::Ordering;
use std::collections::BTreeMap;

pub const SUGGESTED_PREFIX: &str = "suggested.";
pub const DEFAULT_PALETTE_KEYBIND: &str = "mod+k,mod+shift+p";
pub const COMMAND_SEARCH_ID: &str = "commands.search";
pub const COMMAND_PALETTE_ID: &str = "command.palette";
pub const ENTRY_LIMIT: usize = 5;
pub const COMMON_COMMAND_IDS: [&str; 4] = [
    "session.new",
    "workspace.new",
    "session.previous",
    "session.next",
];
pub const COMMON_VIEW_COMMAND_IDS: [&str; 1] = ["review.toggle"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommandSection {
    General,
    Session,
    Navigation,
    Model,
    Terminal,
    Prompt,
}

impl CommandSection {
    pub const ALL: [Self; 6] = [
        Self::General,
        Self::Session,
        Self::Navigation,
        Self::Model,
        Self::Terminal,
        Self::Prompt,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::General => "general",
            Self::Session => "session",
            Self::Navigation => "navigation",
            Self::Model => "model",
            Self::Terminal => "terminal",
            Self::Prompt => "prompt",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "general" => Some(Self::General),
            "session" => Some(Self::Session),
            "navigation" => Some(Self::Navigation),
            "model" => Some(Self::Model),
            "terminal" => Some(Self::Terminal),
            "prompt" => Some(Self::Prompt),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommandSource {
    Palette,
    Keybind,
    Slash,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct CommandOption {
    pub id: String,
    pub plugin: Option<String>,
    pub title: String,
    pub description: Option<String>,
    /// 命令面板额外匹配的关键词，以空格分隔。
    pub keywords: Option<String>,
    pub category: Option<String>,
    /// 设置 > 快捷键里的分组；宿主命令留空，按 id 前缀归类。
    pub section: Option<CommandSection>,
    pub keybind: Option<String>,
    /// 跟随该命令的自定义快捷键；设置 > 快捷键只列出被跟随的命令。
    pub follows: Option<String>,
    pub slash: Option<String>,
    pub slash_arguments: bool,
    /// 紧跟在同名斜杠命令后展示。
    pub slash_after: Option<String>,
    pub suggested: bool,
    /// 命令面板未输入查询时展示；宿主命令改用 id 顺序。
    pub featured: bool,
    pub disabled: bool,
    pub hidden: bool,
    /// 快捷键在文本框聚焦时也生效。
    pub editable: bool,
}

impl CommandOption {
    pub fn new(id: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            ..Default::default()
        }
    }

    pub fn with_keybind(mut self, keybind: impl Into<String>) -> Self {
        self.keybind = Some(keybind.into());
        self
    }

    pub fn with_description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    pub fn with_category(mut self, category: impl Into<String>) -> Self {
        self.category = Some(category.into());
        self
    }

    pub fn with_keywords(mut self, keywords: impl Into<String>) -> Self {
        self.keywords = Some(keywords.into());
        self
    }

    pub fn with_slash(mut self, slash: impl Into<String>) -> Self {
        self.slash = Some(slash.into());
        self
    }

    pub fn with_plugin(mut self, plugin: impl Into<String>) -> Self {
        self.plugin = Some(plugin.into());
        self
    }

    pub fn with_section(mut self, section: CommandSection) -> Self {
        self.section = Some(section);
        self
    }

    pub fn featured(mut self) -> Self {
        self.featured = true;
        self
    }

    pub fn suggested(mut self) -> Self {
        self.suggested = true;
        self
    }

    pub fn disabled(mut self) -> Self {
        self.disabled = true;
        self
    }

    pub fn hidden(mut self) -> Self {
        self.hidden = true;
        self
    }

    pub fn editable(mut self) -> Self {
        self.editable = true;
        self
    }
}

/// 命令面板可展示的命令：排除禁用、隐藏、建议和 `file.open`。
pub fn command_palette_options(options: &[CommandOption]) -> Vec<CommandOption> {
    options
        .iter()
        .filter(|option| {
            !option.disabled
                && !option.hidden
                && !option.id.starts_with(SUGGESTED_PREFIX)
                && option.id != "file.open"
        })
        .cloned()
        .collect()
}

/// 去掉 `suggested.` 前缀，得到自定义快捷键绑定的动作 id。
pub fn action_id(id: &str) -> &str {
    id.strip_prefix(SUGGESTED_PREFIX).unwrap_or(id)
}

// ---------------------------------------------------------------------------
// 快捷键解析与匹配
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Default, Hash)]
pub struct Keybind {
    pub key: String,
    pub ctrl: bool,
    pub meta: bool,
    pub shift: bool,
    pub alt: bool,
}

impl Keybind {
    pub fn signature(&self) -> String {
        keybind_signature(&self.key, self.ctrl, self.meta, self.shift, self.alt)
    }
}

pub fn normalize_key(key: &str) -> String {
    match key {
        "," => "comma".to_string(),
        "+" => "plus".to_string(),
        " " => "space".to_string(),
        other => other.to_lowercase(),
    }
}

/// `+` 与 `=` 在不同的键盘布局下是同一个键，Shift 不再区分它们。
pub fn key_identity(key: &str) -> &str {
    if key == "plus" {
        "="
    } else {
        key
    }
}

pub fn keybind_signature(
    key: &str,
    ctrl: bool,
    meta: bool,
    shift: bool,
    alt: bool,
) -> String {
    let id = key_identity(key);
    let mask = u8::from(ctrl)
        | (u8::from(meta) << 1)
        | (u8::from(shift && id != "=") << 2)
        | (u8::from(alt) << 3);
    format!("{id}:{mask}")
}

/// 按 `+` 拆分组合键，并保留尾随 `+` 作为真实的加号键。
pub fn keybind_combo_parts(combo: &str) -> Vec<String> {
    let parts: Vec<&str> = combo.split('+').collect();
    if parts.last().is_some_and(|part| !part.is_empty()) {
        return parts.into_iter().map(str::to_string).collect();
    }
    let mut result: Vec<String> = parts[..parts.len() - 1]
        .iter()
        .filter(|part| !part.is_empty())
        .map(|part| (*part).to_string())
        .collect();
    result.push("+".into());
    result
}

/// 按指定平台语义解析快捷键串；`mac` 决定 `mod` 映射到 Meta 还是 Ctrl。
pub fn parse_keybind_with(config: &str, mac: bool) -> Vec<Keybind> {
    if config.is_empty() || config == "none" {
        return Vec::new();
    }
    config
        .split(',')
        .map(|combo| {
            let normalized = combo.trim().to_lowercase();
            let mut keybind = Keybind::default();
            for part in keybind_combo_parts(&normalized) {
                match part.as_str() {
                    "ctrl" | "control" => keybind.ctrl = true,
                    "meta" | "cmd" | "command" => keybind.meta = true,
                    "mod" => {
                        if mac {
                            keybind.meta = true;
                        } else {
                            keybind.ctrl = true;
                        }
                    }
                    "alt" | "option" => keybind.alt = true,
                    "shift" => keybind.shift = true,
                    other => keybind.key = normalize_key(other),
                }
            }
            keybind
        })
        .collect()
}

pub fn parse_keybind(config: &str) -> Vec<Keybind> {
    parse_keybind_with(config, cfg!(target_os = "macos"))
}

/// 判断按键事件是否命中任一快捷键；`event.key` 会先归一化。
pub fn match_keybind(keybinds: &[Keybind], event: &Keybind) -> bool {
    let event_key = normalize_key(&event.key);
    let event_key = key_identity(&event_key);
    keybinds.iter().any(|keybind| {
        let key = key_identity(&keybind.key);
        key == event_key
            && keybind.ctrl == event.ctrl
            && keybind.meta == event.meta
            && (key == "=" || keybind.shift == event.shift)
            && keybind.alt == event.alt
    })
}

/// 把每个快捷键签名映射到命令列表；自定义绑定插在同签名的默认绑定前面。
pub fn command_keymap(
    options: &[CommandOption],
    custom: impl Fn(&str) -> bool,
) -> BTreeMap<String, Vec<CommandOption>> {
    let mut map: BTreeMap<String, Vec<CommandOption>> = BTreeMap::new();
    for option in options {
        if option.id.starts_with(SUGGESTED_PREFIX) || option.disabled {
            continue;
        }
        let Some(config) = &option.keybind else {
            continue;
        };
        for keybind in parse_keybind(config) {
            if keybind.key.is_empty() {
                continue;
            }
            let signature = keybind.signature();
            let entry = map.entry(signature).or_default();
            if custom(action_id(&option.id)) {
                entry.insert(0, option.clone());
            } else {
                entry.push(option.clone());
            }
        }
    }
    map
}

/// 宿主命令默认注册项。插件与功能模块的命令由各自的驱动层追加。
pub fn default_host_commands() -> Vec<CommandOption> {
    vec![
        CommandOption::new(COMMAND_PALETTE_ID, "搜索一切")
            .with_keybind(DEFAULT_PALETTE_KEYBIND)
            .hidden(),
        CommandOption::new(COMMAND_SEARCH_ID, "搜索命令").with_category("视图"),
        CommandOption::new("sidebar.toggle", "切换侧边栏")
            .with_keybind("mod+shift+b")
            .with_category("视图"),
        CommandOption::new("terminal.toggle", "切换底部面板")
            .with_keybind("mod+`")
            .with_category("视图"),
        CommandOption::new("settings.open", "打开设置")
            .with_keybind("mod+comma")
            .with_category("设置"),
        CommandOption::new("destination.home", "首页")
            .with_keybind("mod+1")
            .with_category("视图"),
        CommandOption::new("destination.inbox", "收件箱")
            .with_keybind("mod+2")
            .with_category("视图"),
        CommandOption::new("destination.knowledge", "知识库")
            .with_keybind("mod+3")
            .with_category("视图"),
        CommandOption::new("destination.scheduled", "定时任务")
            .with_keybind("mod+4")
            .with_category("视图"),
        CommandOption::new("perfMonitor.toggle", "显示性能监视器").hidden(),
    ]
}

// ---------------------------------------------------------------------------
// 命令面板条目（对应 `palette.ts` 与 `search.ts`）
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum EntryType {
    Command,
    Session,
    Setting,
    File,
}

impl EntryType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Command => "command",
            Self::Session => "session",
            Self::Setting => "setting",
            Self::File => "file",
        }
    }

    /// 搜索结果里的分组优先次序：命令、会话、设置、文件。
    pub fn rank(self) -> u8 {
        match self {
            Self::Command => 0,
            Self::Session => 1,
            Self::Setting => 2,
            Self::File => 3,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct CommandPaletteEntry {
    pub id: String,
    pub entry_type: EntryType,
    pub title: String,
    pub description: Option<String>,
    pub keywords: Option<String>,
    pub keybind: Option<String>,
    pub category: String,
    pub option: Option<CommandOption>,
    pub path: Option<String>,
    pub directory: Option<String>,
    pub session_id: Option<String>,
    pub server: Option<String>,
    /// 会话归属的工作区目录（对应 TS 的 `LocalProject` 目录部分）。
    pub project: Option<String>,
    pub archived: Option<i64>,
    pub updated: Option<i64>,
    /// 设置项标识（对应 TS 的 `SettingsSearchResult`）。
    pub setting: Option<String>,
}

impl Default for EntryType {
    fn default() -> Self {
        Self::Command
    }
}

pub fn create_command_palette_command_entry(
    option: &CommandOption,
    category: &str,
) -> CommandPaletteEntry {
    CommandPaletteEntry {
        id: format!("command:{}", option.id),
        entry_type: EntryType::Command,
        title: option.title.clone(),
        description: option.description.clone(),
        keywords: option.keywords.clone(),
        keybind: option.keybind.clone(),
        category: category.to_string(),
        option: Some(option.clone()),
        ..Default::default()
    }
}

pub fn create_command_palette_file_entry(
    path: &str,
    category: &str,
) -> CommandPaletteEntry {
    CommandPaletteEntry {
        id: format!("file:{path}"),
        entry_type: EntryType::File,
        title: path.to_string(),
        category: category.to_string(),
        path: Some(path.to_string()),
        ..Default::default()
    }
}

/// 按条目 id 去重，保留首次出现的顺序。
pub fn unique_command_palette_entries(
    items: &[CommandPaletteEntry],
) -> Vec<CommandPaletteEntry> {
    let mut seen = std::collections::BTreeSet::new();
    items
        .iter()
        .filter(|item| seen.insert(item.id.clone()))
        .cloned()
        .collect()
}

/// 命令面板打开且无查询时的首屏命令：常用宿主命令、特色插件命令、
/// 视图切换；都没有对应注册项时退回首 ELIGIBLE 条。
pub fn preferred_command_palette_entries(
    options: &[CommandOption],
    category: &str,
) -> Vec<CommandPaletteEntry> {
    let all = command_palette_options(options);
    let mut ids: Vec<&str> = COMMON_COMMAND_IDS.to_vec();
    ids.extend(
        all.iter()
            .filter(|option| option.featured)
            .map(|option| option.id.as_str()),
    );
    ids.extend(COMMON_VIEW_COMMAND_IDS);
    let order: BTreeMap<&str, usize> = ids
        .iter()
        .enumerate()
        .map(|(index, id)| (*id, index))
        .collect();
    let mut picked: Vec<&CommandOption> = all
        .iter()
        .filter(|option| order.contains_key(option.id.as_str()))
        .collect();
    if !picked.is_empty() {
        picked.sort_by_key(|option| order[option.id.as_str()]);
        return picked
            .into_iter()
            .map(|option| create_command_palette_command_entry(option, category))
            .collect();
    }
    all.iter()
        .take(ENTRY_LIMIT)
        .map(|option| create_command_palette_command_entry(option, category))
        .collect()
}

/// 本地过滤：空白查询全部通过；空查询之外按标题、描述、分类、关键词、
/// 路径和会话 id 匹配，会话条目不匹配分组名。
pub fn matches_command_palette_entry(entry: &CommandPaletteEntry, query: &str) -> bool {
    let value = query.trim().to_lowercase();
    if value.is_empty() {
        return true;
    }
    let category =
        (entry.entry_type != EntryType::Session).then_some(entry.category.as_str());
    [
        Some(entry.title.as_str()),
        entry.description.as_deref(),
        category,
        entry.keywords.as_deref(),
        entry.path.as_deref(),
        entry.session_id.as_deref(),
    ]
    .into_iter()
    .flatten()
    .any(|text| text.to_lowercase().contains(&value))
}

/// 结果排序：命令、会话、设置、文件；会话里已打开的标签在前，再按更新时间降序。
pub fn rank_command_palette_entries(
    mut entries: Vec<CommandPaletteEntry>,
    open: impl Fn(&CommandPaletteEntry) -> bool,
) -> Vec<CommandPaletteEntry> {
    entries.sort_by(|first, second| {
        first
            .entry_type
            .rank()
            .cmp(&second.entry_type.rank())
            .then_with(|| {
                if first.entry_type == EntryType::Session
                    && second.entry_type == EntryType::Session
                {
                    open(second)
                        .cmp(&open(first))
                        .then_with(|| {
                            second.updated.unwrap_or(0).cmp(&first.updated.unwrap_or(0))
                        })
                } else {
                    Ordering::Equal
                }
            })
    });
    entries
}
