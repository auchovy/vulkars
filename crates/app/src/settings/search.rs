// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 设置搜索索引与排序（对应 `packages/app/src/settings/search-index.ts`、
//! `search-catalog.ts` 与 `search-results.ts` 的简化实现）。
//!
//! 只依赖纯内存数据：不挂载分页、不请求服务端目录，便于单测与后续接入
//! 真实的服务器/项目列表。条目全部使用中文文案，关键词保留常见英文同义词。

use crate::navigation::SettingsPage;

use super::page_label;

/// 搜索结果里的项目信息；搜索框只需要名称与是否覆盖了自定义图标。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsSearchProject {
    pub id: String,
    pub name: String,
    pub worktree: String,
    /// 项目覆盖了自定义图标时，不再索引颜色配置。
    pub custom_icon: bool,
}

/// 搜索结果使用的服务器摘要。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsSearchServer {
    pub key: String,
    pub name: String,
    pub connected: bool,
    pub projects: Vec<SettingsSearchProject>,
}

/// 构建索引所需的平台与服务端上下文。
#[derive(Clone, Debug)]
pub struct SettingsSearchInput<'a> {
    pub servers: &'a [SettingsSearchServer],
    /// 每个服务器分页展示的当前服务器；只索引它的设置与项目。
    pub selected: Option<&'a str>,
    pub desktop: bool,
    pub mobile: bool,
}

/// 索引中的一条设置项。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsSearchItem {
    pub id: String,
    pub title: String,
    pub description: String,
    pub keywords: String,
    /// 结果分组下的归属说明，例如服务器名称或“服务器名称 · 项目名称”。
    pub owner: String,
    /// 展示用的页面位置，例如“通用 / 行为”“系统通知”。
    pub page_name: String,
    /// 点击结果后跳转的设置分页。
    pub page: SettingsPage,
    pub target: Option<String>,
    pub server: Option<String>,
    pub project: Option<String>,
    pub project_name: Option<String>,
    /// 服务器或项目实体本身。
    pub entity: bool,
    /// 顶层分页，排序时优先。
    pub top_level: bool,
}

/// 搜索结果的展示分类，顺序与 `search.tsx` 的分组一致。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsSearchCategory {
    Pages,
    Settings,
    Projects,
    Servers,
}

impl SettingsSearchCategory {
    pub fn label(self) -> &'static str {
        match self {
            Self::Pages => "页面",
            Self::Settings => "设置",
            Self::Projects => "项目",
            Self::Servers => "服务器",
        }
    }
}

impl SettingsSearchItem {
    /// 结果所属分类；顶层分页优先，其次按是否实体与是否项目划分。
    pub fn category(&self) -> SettingsSearchCategory {
        if self.top_level {
            SettingsSearchCategory::Pages
        } else if !self.entity {
            SettingsSearchCategory::Settings
        } else if self.project.is_some() {
            SettingsSearchCategory::Projects
        } else {
            SettingsSearchCategory::Servers
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Availability {
    All,
    Desktop,
    Mobile,
}

struct CatalogEntry {
    page: SettingsPage,
    label: &'static str,
    keywords: &'static str,
    description: &'static str,
    target: Option<&'static str>,
    section: Option<&'static str>,
    availability: Availability,
}

const fn entry(
    page: SettingsPage,
    label: &'static str,
    keywords: &'static str,
    description: &'static str,
    target: Option<&'static str>,
    section: Option<&'static str>,
) -> CatalogEntry {
    CatalogEntry {
        page,
        label,
        keywords,
        description,
        target,
        section,
        availability: Availability::All,
    }
}

const fn desktop(
    page: SettingsPage,
    label: &'static str,
    keywords: &'static str,
    description: &'static str,
    target: Option<&'static str>,
) -> CatalogEntry {
    CatalogEntry {
        page,
        label,
        keywords,
        description,
        target,
        section: None,
        availability: Availability::Desktop,
    }
}

const fn mobile(
    page: SettingsPage,
    label: &'static str,
    keywords: &'static str,
    description: &'static str,
    target: Option<&'static str>,
) -> CatalogEntry {
    CatalogEntry {
        page,
        label,
        keywords,
        description,
        target,
        section: None,
        availability: Availability::Mobile,
    }
}

/// 顶层分页标签，对应 `search-catalog.ts` 中每个根标签的入口。
const PAGE_ENTRIES: &[CatalogEntry] = &[
    entry(
        SettingsPage::General,
        "通用",
        "general preferences 偏好",
        "",
        None,
        None,
    ),
    entry(
        SettingsPage::Appearance,
        "外观",
        "appearance theme color 主题 配色",
        "",
        None,
        None,
    ),
    entry(
        SettingsPage::Notifications,
        "通知",
        "notifications 系统通知",
        "",
        None,
        None,
    ),
    entry(
        SettingsPage::Keybinds,
        "快捷键",
        "keybind keyboard hotkey shortcuts 按键",
        "",
        None,
        None,
    ),
    entry(
        SettingsPage::About,
        "关于",
        "about version license credits 关于 版本 许可 致谢",
        "",
        None,
        None,
    ),
    entry(
        SettingsPage::Experimental,
        "实验",
        "experiments preview beta 预览 实验性",
        "",
        None,
        None,
    ),
    entry(
        SettingsPage::Permissions,
        "权限",
        "permissions approve allow 权限 审批",
        "",
        None,
        None,
    ),
    entry(
        SettingsPage::Workspaces,
        "工作区",
        "workspaces worktree 工作区 工作树",
        "",
        None,
        None,
    ),
    entry(
        SettingsPage::Memory,
        "记忆",
        "memory recall remember 记忆",
        "",
        None,
        None,
    ),
    entry(
        SettingsPage::Models,
        "模型",
        "model picker visibility 模型",
        "",
        None,
        None,
    ),
    entry(
        SettingsPage::Providers,
        "提供商",
        "connect api key credentials provider 提供商",
        "",
        None,
        None,
    ),
    entry(
        SettingsPage::Servers,
        "服务器",
        "server connection 服务器",
        "",
        None,
        None,
    ),
    entry(
        SettingsPage::Trash,
        "回收站",
        "trash deleted restore recycle bin 回收站 删除",
        "",
        None,
        None,
    ),
];

/// 客户端设置行，对应 `clientSettings`。
const CLIENT_SETTINGS: &[CatalogEntry] = &[
    entry(
        SettingsPage::General,
        "语言",
        "language locale 语言 显示语言",
        "更改 Vulkara 的显示语言",
        Some("settings-language"),
        None,
    ),
    entry(
        SettingsPage::General,
        "默认环境",
        "worktree workspace default destination 默认环境",
        "选择新会话的启动位置",
        Some("settings-workspace-destination"),
        None,
    ),
    entry(
        SettingsPage::General,
        "后续消息行为",
        "queue steer follow up 后续消息 行为",
        "选择将后续消息加入队列还是引导当前轮次。使用 mod+enter 切换。",
        Some("settings-follow-up-behavior"),
        Some("行为"),
    ),
    desktop(
        SettingsPage::General,
        "双指缩放",
        "pinch zoom gesture 手势",
        "允许使用触控板双指捏合和 Ctrl+滚轮手势缩放",
        Some("settings-pinch-zoom"),
    ),
    desktop(
        SettingsPage::General,
        "拼写检查",
        "spelling spell check dictionary 拼写",
        "输入时为拼错的单词加下划线",
        Some("settings-spellcheck"),
    ),
    mobile(
        SettingsPage::General,
        "底部导航",
        "mobile titlebar bottom 移动端",
        "在移动设备上将标题栏和会话标签页置于屏幕底部",
        Some("settings-mobile-titlebar-bottom"),
    ),
    entry(
        SettingsPage::General,
        "显示智能体",
        "show custom agents 智能体",
        "在输入框中切换智能体。隐藏时默认使用 Build 智能体。",
        Some("settings-show-custom-agents"),
        Some("行为"),
    ),
    entry(
        SettingsPage::General,
        "工作详情",
        "transcript view 工作详情 详情",
        "选择每轮工作在展开前显示多少内容。",
        Some("settings-transcript-view"),
        Some("行为"),
    ),
    entry(
        SettingsPage::General,
        "时间轴宽度",
        "timeline width layout 时间轴 宽度",
        "较窄的布局更便于浏览，较宽的布局可一次显示更多内容。",
        Some("settings-timeline-width"),
        Some("行为"),
    ),
    entry(
        SettingsPage::General,
        "折叠工作",
        "collapse timing 折叠 工作",
        "已结束的一轮何时折叠其工作：立即，或在你发送下一条消息时。",
        Some("settings-collapse-timing"),
        Some("行为"),
    ),
    entry(
        SettingsPage::Permissions,
        "自动接受权限",
        "permissions approve allow auto accept default 自动接受 权限",
        "无需询问即可批准权限请求。项目可在其设置中覆盖此行为。",
        Some("settings-auto-accept-permissions"),
        None,
    ),
    entry(
        SettingsPage::Experimental,
        "新问题界面",
        "question answers keyboard dock redesign 新问题界面",
        "预览以键盘为优先的问题停靠栏",
        Some("settings-new-question-ui"),
        None,
    ),
    entry(
        SettingsPage::Experimental,
        "跨设备共享",
        "share machine device cross-device transfer 跨设备 共享",
        "通过分发服务在你的多台电脑之间共享会话",
        Some("settings-cross-device-share"),
        None,
    ),
    entry(
        SettingsPage::Appearance,
        "配色方案",
        "dark mode light mode system 深色 浅色 跟随系统 配色 主题",
        "",
        Some("settings-color-scheme"),
        None,
    ),
    entry(
        SettingsPage::Appearance,
        "界面字体",
        "interface typeface 界面 字体",
        "选择整个界面使用的字体",
        Some("settings-ui-font"),
        None,
    ),
    entry(
        SettingsPage::Appearance,
        "代码字体",
        "code typeface 代码 字体",
        "选择代码块、行内代码与工具输出使用的字体",
        Some("settings-code-font"),
        None,
    ),
    entry(
        SettingsPage::Appearance,
        "终端字体",
        "terminal typeface termfont 终端 字体",
        "选择终端使用的字体",
        Some("settings-terminal-font"),
        None,
    ),
    desktop(
        SettingsPage::Appearance,
        "缩放",
        "scale size text font larger bigger accessibility 缩放",
        "放大应用中的文字和控件",
        Some("settings-zoom"),
    ),
    entry(
        SettingsPage::Appearance,
        "减少动态效果",
        "animation accessibility motion 减少 动态效果",
        "减少动画并尊重系统设置",
        Some("settings-reduce-motion"),
        None,
    ),
];

/// 服务器级设置行，对应 `serverSettings`。
const SERVER_SETTINGS: &[CatalogEntry] = &[
    entry(
        SettingsPage::Memory,
        "记忆注入",
        "memory injection auto inject trigger vector semantic embedding 注入 检索",
        "每次请求前启用哪些检索通道。语义通道需要本机的向量运行时，安装包已内置。",
        Some("settings-memory-inject"),
        None,
    ),
    entry(
        SettingsPage::Memory,
        "注入字数上限",
        "memory injected characters budget token limit 字符 上限",
        "每次请求追加的记忆内容块的字符上限。",
        Some("settings-memory-inject-budget"),
        None,
    ),
    entry(
        SettingsPage::Memory,
        "列表条数上限",
        "memory listing entries limit 条数 上限",
        "每个作用域的记忆列表最多返回多少条。",
        Some("settings-memory-max-entries"),
        None,
    ),
    entry(
        SettingsPage::Servers,
        "终端 Shell",
        "bash zsh powershell shell 终端",
        "选择终端使用的 shell。兼容的 shell 也会用于智能体工具调用。",
        Some("settings-shell"),
        None,
    ),
];

/// 通知与音效设置行；它们属于 `clientSettings`，单独列出以便阅读。
const NOTIFICATION_SETTINGS: &[CatalogEntry] = &[
    entry(
        SettingsPage::Notifications,
        "智能体",
        "desktop notifications agent 智能体 系统通知",
        "当智能体完成或需要注意时显示系统通知",
        Some("settings-notifications-agent"),
        Some("系统通知"),
    ),
    entry(
        SettingsPage::Notifications,
        "权限",
        "desktop notifications permissions 权限 系统通知",
        "当需要权限时显示系统通知",
        Some("settings-notifications-permissions"),
        Some("系统通知"),
    ),
    entry(
        SettingsPage::Notifications,
        "问题",
        "desktop notifications questions mcp elicitation input 问题 系统通知",
        "当智能体提问时显示系统通知",
        Some("settings-notifications-questions"),
        Some("系统通知"),
    ),
    entry(
        SettingsPage::Notifications,
        "错误",
        "desktop notifications errors 错误 系统通知",
        "发生错误时显示系统通知",
        Some("settings-notifications-errors"),
        Some("系统通知"),
    ),
    entry(
        SettingsPage::Notifications,
        "智能体",
        "sound audio agent 智能体 音效",
        "当智能体完成或需要注意时播放声音",
        Some("settings-sounds-agent"),
        Some("音效"),
    ),
    entry(
        SettingsPage::Notifications,
        "权限",
        "sound audio permissions 权限 音效",
        "当需要权限时播放声音",
        Some("settings-sounds-permissions"),
        Some("音效"),
    ),
    entry(
        SettingsPage::Notifications,
        "问题",
        "sound audio questions mcp elicitation input 问题 音效",
        "当智能体提问时播放声音",
        Some("settings-sounds-questions"),
        Some("音效"),
    ),
    entry(
        SettingsPage::Notifications,
        "错误",
        "sound audio errors 错误 音效",
        "发生错误时播放声音",
        Some("settings-sounds-errors"),
        Some("音效"),
    ),
];

/// 项目设置行，对应 `projectSettings`。
const PROJECT_SETTINGS: &[CatalogEntry] = &[
    entry(
        SettingsPage::General,
        "项目名称",
        "rename name 项目名称",
        "在 Vulkara 中此项目显示的名称",
        Some("settings-project-name"),
        None,
    ),
    entry(
        SettingsPage::General,
        "项目路径",
        "directory folder move 路径 目录",
        "此项目使用的工作目录。原目录下的会话会一起迁移。",
        Some("settings-project-path"),
        None,
    ),
    entry(
        SettingsPage::General,
        "图标",
        "icon image avatar 图标",
        "建议：128×128 像素。点击或拖动上传图片。",
        Some("settings-project-icon"),
        None,
    ),
    entry(
        SettingsPage::General,
        "颜色",
        "color 颜色",
        "当未设置自定义图片时用于项目图标",
        Some("settings-project-color"),
        None,
    ),
    entry(
        SettingsPage::Permissions,
        "自动接受权限",
        "permissions approve allow auto accept 自动接受 权限",
        "不询问即自动批准此项目的权限请求",
        Some("settings-project-auto-accept-permissions"),
        None,
    ),
];

/// 构建设置搜索索引：顶层分页、客户端设置行、通知与音效、所选服务器的
/// 设置与项目，以及所有服务器与项目的实体入口。
pub fn settings_search_index(input: &SettingsSearchInput<'_>) -> Vec<SettingsSearchItem> {
    let mut items = Vec::new();
    let multiple = input.servers.len() > 1;

    for page in [
        SettingsPage::General,
        SettingsPage::Appearance,
        SettingsPage::Notifications,
        SettingsPage::Keybinds,
        SettingsPage::Permissions,
        SettingsPage::Workspaces,
        SettingsPage::Experimental,
        SettingsPage::Memory,
        SettingsPage::Models,
        SettingsPage::Providers,
        SettingsPage::Servers,
        SettingsPage::Trash,
        SettingsPage::About,
    ] {
        let entry = PAGE_ENTRIES
            .iter()
            .find(|entry| entry.page == page)
            .expect("每个设置分页都有顶层入口");
        let is_server_page = matches!(
            page,
            SettingsPage::Workspaces
                | SettingsPage::Memory
                | SettingsPage::Models
                | SettingsPage::Providers
                | SettingsPage::Servers
                | SettingsPage::Trash
        );
        if is_server_page {
            // 服务器分页只在索引所选服务器时出现。
            continue;
        }
        items.push(client_item(entry, input, ""));
    }

    for entry in CLIENT_SETTINGS
        .iter()
        .chain(NOTIFICATION_SETTINGS)
        .filter(|entry| available(entry, input))
    {
        items.push(client_item(entry, input, ""));
    }

    for server in input.servers {
        items.push(SettingsSearchItem {
            id: format!("server:{}", server.key),
            title: server.name.clone(),
            description: String::new(),
            keywords: String::new(),
            owner: "服务器".to_string(),
            page_name: "连接".to_string(),
            page: SettingsPage::Servers,
            target: None,
            server: Some(server.key.clone()),
            project: None,
            project_name: None,
            entity: true,
            top_level: false,
        });

        if !server.connected || input.selected != Some(server.key.as_str()) {
            continue;
        }

        for entry in SERVER_SETTINGS.iter().filter(|entry| available(entry, input)) {
            items.push(server_item(entry, server, multiple));
        }

        for page in [
            SettingsPage::Workspaces,
            SettingsPage::Memory,
            SettingsPage::Models,
            SettingsPage::Providers,
            SettingsPage::Servers,
            SettingsPage::Trash,
        ] {
            if let Some(entry) = PAGE_ENTRIES.iter().find(|entry| entry.page == page) {
                items.push(server_item(entry, server, multiple));
            }
        }

        for project in &server.projects {
            let destination_page = SettingsPage::General;
            items.push(SettingsSearchItem {
                id: format!("project:{}:{}", server.key, project.worktree),
                title: project.name.clone(),
                description: String::new(),
                keywords: String::new(),
                owner: server.name.clone(),
                page_name: "项目".to_string(),
                page: destination_page,
                target: None,
                server: Some(server.key.clone()),
                project: Some(project.worktree.clone()),
                project_name: None,
                entity: true,
                top_level: false,
            });

            for entry in PROJECT_SETTINGS {
                if entry.target == Some("settings-project-color") && project.custom_icon {
                    continue;
                }
                items.push(SettingsSearchItem {
                    id: format!(
                        "project-setting|{}|{}|{}|{}|{}",
                        server.key,
                        project.worktree,
                        page_slug(entry.page),
                        entry.target.unwrap_or(""),
                        entry.label
                    ),
                    title: entry.label.to_string(),
                    description: entry.description.to_string(),
                    keywords: entry.keywords.to_string(),
                    owner: format!("{} · {}", server.name, project.name),
                    page_name: page_label(entry.page).to_string(),
                    page: entry.page,
                    target: entry.target.map(str::to_string),
                    server: Some(server.key.clone()),
                    project: Some(project.worktree.clone()),
                    project_name: Some(project.name.clone()),
                    entity: false,
                    top_level: false,
                });
            }
        }
    }

    items
}

fn page_slug(page: SettingsPage) -> &'static str {
    match page {
        SettingsPage::General => "general",
        SettingsPage::Appearance => "appearance",
        SettingsPage::Keybinds => "keybinds",
        SettingsPage::Permissions => "permissions",
        SettingsPage::Workspaces => "workspaces",
        SettingsPage::Experimental => "experimental",
        SettingsPage::Notifications => "notifications",
        SettingsPage::Memory => "memory",
        SettingsPage::Models => "models",
        SettingsPage::Providers => "providers",
        SettingsPage::Servers => "servers",
        SettingsPage::Trash => "trash",
        SettingsPage::About => "about",
    }
}

fn available(entry: &CatalogEntry, input: &SettingsSearchInput<'_>) -> bool {
    match entry.availability {
        Availability::All => true,
        Availability::Desktop => input.desktop,
        Availability::Mobile => input.mobile,
    }
}

fn client_item(entry: &CatalogEntry, input: &SettingsSearchInput<'_>, owner: &str) -> SettingsSearchItem {
    let top_level = entry.target.is_none();
    let page_name = if entry.page == SettingsPage::General && entry.target.is_some() {
        match entry.section {
            Some(section) => format!("{} / {}", page_label(entry.page), section),
            None => page_label(entry.page).to_string(),
        }
    } else if let Some(section) = entry.section {
        section.to_string()
    } else {
        page_label(entry.page).to_string()
    };
    let server = match entry.page {
        SettingsPage::Appearance
        | SettingsPage::General
        | SettingsPage::Notifications
        | SettingsPage::Keybinds
        | SettingsPage::Permissions
        | SettingsPage::Experimental
        | SettingsPage::About => None,
        _ => input.selected.map(str::to_string),
    };
    SettingsSearchItem {
        id: format!(
            "client|{}|{}|{}",
            page_slug(entry.page),
            entry.target.unwrap_or(""),
            entry.label
        ),
        title: entry.label.to_string(),
        description: entry.description.to_string(),
        keywords: entry.keywords.to_string(),
        owner: owner.to_string(),
        page_name,
        page: entry.page,
        target: entry.target.map(str::to_string),
        server,
        project: None,
        project_name: None,
        entity: false,
        top_level,
    }
}

fn server_item(
    entry: &CatalogEntry,
    server: &SettingsSearchServer,
    multiple: bool,
) -> SettingsSearchItem {
    let top_level = entry.target.is_none();
    let page_name = match entry.section {
        Some(section) => section.to_string(),
        None if multiple && entry.page == SettingsPage::Servers => "服务器".to_string(),
        None => page_label(entry.page).to_string(),
    };
    SettingsSearchItem {
        id: format!(
            "server-setting|{}|{}|{}|{}",
            server.key,
            page_slug(entry.page),
            entry.target.unwrap_or(""),
            entry.label
        ),
        title: entry.label.to_string(),
        description: entry.description.to_string(),
        keywords: entry.keywords.to_string(),
        owner: server.name.clone(),
        page_name,
        page: entry.page,
        target: entry.target.map(str::to_string),
        server: Some(server.key.clone()),
        project: None,
        project_name: None,
        entity: false,
        top_level,
    }
}

/// 归一化查询与标题：全角转半角、转小写、合并空白。
pub fn normalize(value: &str) -> String {
    let mut normalized = String::with_capacity(value.len());
    for ch in value.chars() {
        let mapped = match ch as u32 {
            0x3000 => ' ',
            0xff01..=0xff5e => char::from_u32(ch as u32 - 0xfee0).unwrap_or(ch),
            _ => ch,
        };
        for lower in mapped.to_lowercase() {
            normalized.push(lower);
        }
    }
    normalized
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// 子序列模糊匹配得分：查询字符按顺序出现在目标中时返回覆盖率。
fn fuzzy_score(query: &str, target: &str) -> f64 {
    if query.is_empty() || target.is_empty() {
        return 0.;
    }
    if query == target {
        return 1.;
    }
    let chars: Vec<char> = query.chars().collect();
    let mut index = 0;
    for ch in target.chars() {
        if index < chars.len() && chars[index] == ch {
            index += 1;
        }
    }
    if index < chars.len() {
        return 0.;
    }
    (chars.len() as f64) / (target.chars().count() as f64)
}

/// 按查询过滤并排序设置条目；无查询时返回空列表。
pub fn rank(query: &str, items: &[SettingsSearchItem]) -> Vec<SettingsSearchItem> {
    let value = normalize(query);
    if value.is_empty() {
        return Vec::new();
    }

    let mut ranked: Vec<(SettingsSearchItem, u8)> = items
        .iter()
        .filter_map(|item| {
            let query = qualify_project(&value, item)?;
            score_item(&query, item).map(|score| (item.clone(), score))
        })
        .collect();

    ranked.sort_by(|(a, a_score), (b, b_score)| {
        b.top_level
            .cmp(&a.top_level)
            .then_with(|| b_score.cmp(a_score))
            .then_with(|| a.title.cmp(&b.title))
            .then_with(|| a.id.cmp(&b.id))
    });

    ranked.into_iter().map(|(item, _)| item).collect()
}

/// 项目级条目要求查询包含项目名；返回去掉项目名后的剩余查询。
fn qualify_project(value: &str, item: &SettingsSearchItem) -> Option<String> {
    let Some(project_name) = item.project_name.as_deref() else {
        return Some(value.to_string());
    };
    let name = normalize(project_name);
    let wrapped = format!(" {value} ");
    let needle = format!(" {name} ");
    if name.is_empty() || !wrapped.contains(&needle) {
        return None;
    }
    let remaining = normalize(&wrapped.replacen(&needle, " ", 1));
    (!remaining.is_empty()).then_some(remaining)
}

fn score_item(query: &str, item: &SettingsSearchItem) -> Option<u8> {
    let tokens: Vec<&str> = query.split(' ').collect();
    let title = normalize(&item.title);
    let keywords = normalize(&item.keywords);
    let primary = normalize(&format!("{} {}", item.title, item.keywords));
    let description = normalize(&item.description);
    let context = normalize(&format!(
        "{} {}",
        item.owner,
        if item.entity {
            ""
        } else {
            &item.page_name
        }
    ));
    let fuzzy = fuzzy_score(query, &title).max(fuzzy_score(query, &keywords));
    let primary_with_description = format!("{primary} {description}");

    // 上下文只用于限定范围：项目名本身不应把该项目下所有设置都搜出来。
    if !tokens
        .iter()
        .any(|token| primary_with_description.contains(token))
        && fuzzy < 0.6
    {
        return None;
    }

    let every = |haystack: &str| tokens.iter().all(|token| haystack.contains(token));
    let score = if title == query {
        5
    } else if every(&title) {
        4
    } else if every(&primary) {
        3
    } else if every(&format!("{primary} {description} {context}")) {
        2
    } else if fuzzy >= 0.6 {
        1
    } else {
        0
    };
    (score > 0).then_some(score)
}

/// 取排名最前的条目，并让同一分类连续显示，对应 `search.tsx` 的 `shown`。
pub fn group_results(ranked: &[SettingsSearchItem]) -> Vec<SettingsSearchItem> {
    let top = &ranked[..ranked.len().min(60)];
    let mut categories: Vec<SettingsSearchCategory> = Vec::new();
    for item in top {
        let category = item.category();
        if !categories.contains(&category) {
            categories.push(category);
        }
    }
    categories
        .into_iter()
        .flat_map(|category| {
            top.iter()
                .filter(move |item| item.category() == category)
                .cloned()
        })
        .collect()
}
