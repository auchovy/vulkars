// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 桌面菜单树与快捷键配置（对应 `packages/app/src/shell/commands/desktop-menu.ts`）。
//!
//! 这是与界面无关的纯数据：标签使用中文，加速键使用 GPUI 的 keystroke 语法
//! （例如 `ctrl-shift-n`）。Electron role 自带的 macOS 默认快捷键在
//! [`Item::accelerator`] 里补齐；Windows 沿用配置中显式写出的加速键。

/// 菜单可见的平台，对应 `DesktopMenuPlatform`。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Platform {
    Macos,
    Windows,
}

impl Platform {
    /// 当前构建运行的平台；Windows 之外的非 macOS 平台共用应用内菜单栏。
    pub const fn host() -> Self {
        if cfg!(target_os = "macos") {
            Self::Macos
        } else {
            Self::Windows
        }
    }
}

/// 一组平台开关，对应配置里的 `platforms` 字段；缺省为全部平台可见。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Platforms {
    macos: bool,
    windows: bool,
}

impl Platforms {
    pub const ALL: Self = Self {
        macos: true,
        windows: true,
    };
    pub const MACOS: Self = Self {
        macos: true,
        windows: false,
    };

    pub const fn contains(self, platform: Platform) -> bool {
        match platform {
            Platform::Macos => self.macos,
            Platform::Windows => self.windows,
        }
    }
}

/// 由渲染进程命令系统执行的菜单命令。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Command {
    LogsExport,
    TabNew,
    SettingsOpen,
    SidebarToggle,
    TerminalToggle,
    PerfMonitorToggle,
    CommonGoBack,
    CommonGoForward,
    SessionPrevious,
    SessionNext,
}

/// 由主进程直接执行的菜单动作。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    AppRelaunch,
    EditUndo,
    EditRedo,
    EditCut,
    EditCopy,
    EditPaste,
    EditDelete,
    EditSelectAll,
    ViewReload,
    ViewToggleDevTools,
    ViewResetZoom,
    ViewZoomIn,
    ViewZoomOut,
    ViewToggleFullscreen,
    WindowNew,
    WindowClose,
    WindowMinimize,
    WindowToggleMaximize,
}

/// Electron 的菜单角色，对应 `DesktopMenuRole`。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Role {
    About,
    Close,
    Copy,
    Cut,
    Hide,
    HideOthers,
    Paste,
    Quit,
    Redo,
    Reload,
    SelectAll,
    ToggleDevTools,
    ToggleFullscreen,
    Undo,
    Unhide,
    WindowMenu,
}

/// 由渲染进程维护勾选状态的开关项。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Toggle {
    PerfMonitor,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Accelerators {
    pub macos: Option<&'static str>,
    pub windows: Option<&'static str>,
}

/// 一个菜单条目；字段与 `DesktopMenuItem` 一一对应。
#[derive(Clone, Copy)]
pub struct Item {
    /// 唯一标识：`command ?? action ?? role`，href 条目使用固定键名。
    pub key: &'static str,
    pub label: &'static str,
    pub command: Option<Command>,
    pub action: Option<Action>,
    pub role: Option<Role>,
    pub href: Option<&'static str>,
    pub toggle: Option<Toggle>,
    pub accelerators: Accelerators,
}

impl Item {
    const fn new(key: &'static str, label: &'static str) -> Self {
        Self {
            key,
            label,
            command: None,
            action: None,
            role: None,
            href: None,
            toggle: None,
            accelerators: Accelerators {
                macos: None,
                windows: None,
            },
        }
    }

    const fn command(mut self, command: Command) -> Self {
        self.command = Some(command);
        self
    }

    const fn action(mut self, action: Action) -> Self {
        self.action = Some(action);
        self
    }

    const fn role(mut self, role: Role) -> Self {
        self.role = Some(role);
        self
    }

    const fn href(mut self, href: &'static str) -> Self {
        self.href = Some(href);
        self
    }

    const fn toggle(mut self, toggle: Toggle) -> Self {
        self.toggle = Some(toggle);
        self
    }

    const fn accel(mut self, platform: Platform, keystroke: &'static str) -> Self {
        match platform {
            Platform::Macos => self.accelerators.macos = Some(keystroke),
            Platform::Windows => self.accelerators.windows = Some(keystroke),
        }
        self
    }

    /// 指定平台上的快捷键：显式配置优先，其次取 role 的默认值。
    pub fn accelerator(&self, platform: Platform) -> Option<&'static str> {
        let explicit = match platform {
            Platform::Macos => self.accelerators.macos,
            Platform::Windows => self.accelerators.windows,
        };
        explicit.or_else(|| self.role.and_then(|role| role_accelerator(role, platform)))
    }
}

/// Electron 原生菜单角色自带的默认快捷键，按 macOS 惯例补齐。
fn role_accelerator(role: Role, platform: Platform) -> Option<&'static str> {
    match (platform, role) {
        (Platform::Macos, Role::Undo) => Some("cmd-z"),
        (Platform::Macos, Role::Redo) => Some("shift-cmd-z"),
        (Platform::Macos, Role::Cut) => Some("cmd-x"),
        (Platform::Macos, Role::Copy) => Some("cmd-c"),
        (Platform::Macos, Role::Paste) => Some("cmd-v"),
        (Platform::Macos, Role::SelectAll) => Some("cmd-a"),
        (Platform::Macos, Role::Hide) => Some("cmd-h"),
        (Platform::Macos, Role::HideOthers) => Some("alt-cmd-h"),
        (Platform::Macos, Role::Quit) => Some("cmd-q"),
        (Platform::Macos, Role::Reload) => Some("cmd-r"),
        (Platform::Macos, Role::ToggleDevTools) => Some("alt-cmd-i"),
        (Platform::Macos, Role::ToggleFullscreen) => Some("ctrl-cmd-f"),
        _ => None,
    }
}

/// 菜单条目，对应 `DesktopMenuEntry`。
#[derive(Clone, Copy)]
pub enum Entry {
    Item(Item),
    Separator,
}

/// 顶层菜单，对应 `DesktopMenu`。
#[derive(Clone, Copy)]
pub struct Menu {
    pub id: &'static str,
    pub label: &'static str,
    pub role: Option<Role>,
    pub platforms: Platforms,
    pub items: &'static [Entry],
}

/// 标题栏里直接平铺的顶层菜单，其余菜单留在完整菜单树中。
pub const BAR_MENU_IDS: [&str; 3] = ["file", "edit", "view"];

impl Menu {
    pub const fn visible_on(&self, platform: Platform) -> bool {
        self.platforms.contains(platform)
    }
}

static APP_ITEMS: &[Entry] = &[
    Entry::Item(Item::new("about", "关于 Vulkara").role(Role::About)),
    Entry::Item(
        Item::new("view.reload", "重新加载 Webview").action(Action::ViewReload),
    ),
    Entry::Item(Item::new("app.relaunch", "重启").action(Action::AppRelaunch)),
    Entry::Item(
        Item::new("logs.export", "导出日志…").command(Command::LogsExport),
    ),
    Entry::Separator,
    Entry::Item(Item::new("hide", "隐藏 Vulkara").role(Role::Hide)),
    Entry::Item(Item::new("hideOthers", "隐藏其他").role(Role::HideOthers)),
    Entry::Item(Item::new("unhide", "全部显示").role(Role::Unhide)),
    Entry::Separator,
    Entry::Item(Item::new("quit", "退出 Vulkara").role(Role::Quit)),
];

static FILE_ITEMS: &[Entry] = &[
    Entry::Item(
        Item::new("tab.new", "新建会话")
            .command(Command::TabNew)
            .accel(Platform::Macos, "cmd-n"),
    ),
    Entry::Item(
        Item::new("file.open", "打开文件…")
            .accel(Platform::Macos, "cmd-o")
            .accel(Platform::Windows, "ctrl-o"),
    ),
    Entry::Item(
        Item::new("settings.open", "设置")
            .command(Command::SettingsOpen)
            .accel(Platform::Macos, "cmd-,")
            .accel(Platform::Windows, "ctrl-,"),
    ),
    Entry::Item(
        Item::new("window.new", "新建窗口")
            .action(Action::WindowNew)
            .accel(Platform::Macos, "cmd-shift-n")
            .accel(Platform::Windows, "ctrl-shift-n"),
    ),
    Entry::Separator,
    Entry::Item(
        Item::new("window.close", "关闭窗口")
            .action(Action::WindowClose)
            .role(Role::Close)
            .accel(Platform::Macos, "shift-cmd-w")
            .accel(Platform::Windows, "ctrl-shift-w"),
    ),
];

static EDIT_ITEMS: &[Entry] = &[
    Entry::Item(
        Item::new("edit.undo", "撤销")
            .action(Action::EditUndo)
            .role(Role::Undo)
            .accel(Platform::Windows, "ctrl-z"),
    ),
    Entry::Item(
        Item::new("edit.redo", "重做")
            .action(Action::EditRedo)
            .role(Role::Redo)
            .accel(Platform::Windows, "ctrl-y"),
    ),
    Entry::Separator,
    Entry::Item(
        Item::new("edit.cut", "剪切")
            .action(Action::EditCut)
            .role(Role::Cut)
            .accel(Platform::Windows, "ctrl-x"),
    ),
    Entry::Item(
        Item::new("edit.copy", "复制")
            .action(Action::EditCopy)
            .role(Role::Copy)
            .accel(Platform::Windows, "ctrl-c"),
    ),
    Entry::Item(
        Item::new("edit.paste", "粘贴")
            .action(Action::EditPaste)
            .role(Role::Paste)
            .accel(Platform::Windows, "ctrl-v"),
    ),
    Entry::Item(Item::new("edit.delete", "删除").action(Action::EditDelete)),
    Entry::Item(
        Item::new("edit.selectAll", "全选")
            .action(Action::EditSelectAll)
            .role(Role::SelectAll)
            .accel(Platform::Windows, "ctrl-a"),
    ),
];

static VIEW_ITEMS: &[Entry] = &[
    Entry::Item(
        Item::new("sidebar.toggle", "切换侧边栏")
            .command(Command::SidebarToggle)
            .accel(Platform::Macos, "shift-cmd-b"),
    ),
    Entry::Item(
        Item::new("terminal.toggle", "切换终端")
            .command(Command::TerminalToggle)
            .accel(Platform::Macos, "ctrl-`"),
    ),
    Entry::Separator,
    Entry::Item(
        Item::new("view.reload", "重新加载")
            .action(Action::ViewReload)
            .role(Role::Reload),
    ),
    Entry::Item(
        Item::new("view.toggleDevTools", "切换开发人员工具")
            .action(Action::ViewToggleDevTools)
            .role(Role::ToggleDevTools),
    ),
    Entry::Item(
        Item::new("perfMonitor.toggle", "性能分析")
            .command(Command::PerfMonitorToggle)
            .toggle(Toggle::PerfMonitor),
    ),
    Entry::Separator,
    Entry::Item(
        Item::new("view.resetZoom", "默认大小")
            .action(Action::ViewResetZoom)
            .accel(Platform::Macos, "cmd-0")
            .accel(Platform::Windows, "ctrl-0"),
    ),
    Entry::Item(
        Item::new("view.zoomIn", "放大")
            .action(Action::ViewZoomIn)
            .accel(Platform::Macos, "cmd-=")
            .accel(Platform::Windows, "ctrl-="),
    ),
    Entry::Item(
        Item::new("view.zoomOut", "缩小")
            .action(Action::ViewZoomOut)
            .accel(Platform::Macos, "cmd--")
            .accel(Platform::Windows, "ctrl--"),
    ),
    Entry::Separator,
    Entry::Item(
        Item::new("view.toggleFullscreen", "切换全屏显示")
            .action(Action::ViewToggleFullscreen)
            .role(Role::ToggleFullscreen),
    ),
];

static GO_ITEMS: &[Entry] = &[
    Entry::Item(
        Item::new("common.goBack", "后退")
            .command(Command::CommonGoBack)
            .accel(Platform::Macos, "cmd-["),
    ),
    Entry::Item(
        Item::new("common.goForward", "前进")
            .command(Command::CommonGoForward)
            .accel(Platform::Macos, "cmd-]"),
    ),
    Entry::Separator,
    Entry::Item(
        Item::new("session.previous", "上一个会话")
            .command(Command::SessionPrevious)
            .accel(Platform::Macos, "alt-up"),
    ),
    Entry::Item(
        Item::new("session.next", "下一个会话")
            .command(Command::SessionNext)
            .accel(Platform::Macos, "alt-down"),
    ),
];

static WINDOW_ITEMS: &[Entry] = &[
    Entry::Item(
        Item::new("window.minimize", "最小化").action(Action::WindowMinimize),
    ),
    Entry::Item(
        Item::new("window.toggleMaximize", "最大化").action(Action::WindowToggleMaximize),
    ),
    Entry::Separator,
    Entry::Item(
        Item::new("window.close", "关闭窗口").action(Action::WindowClose),
    ),
];

static HELP_ITEMS: &[Entry] = &[
    Entry::Item(
        Item::new("help.documentation", "Vulkara 文档")
            .href("https://vulk.auchovy.com/v2/docs"),
    ),
    Entry::Item(
        Item::new("help.supportForum", "支持论坛")
            .href("https://discord.com/invite/vulkara"),
    ),
    Entry::Item(
        Item::new("logs.export", "导出日志…").command(Command::LogsExport),
    ),
    Entry::Separator,
    Entry::Item(
        Item::new("help.shareFeedback", "提供反馈").href(
            "https://github.com/auchovy/vulkara/issues/new?template=feature_request.yml",
        ),
    ),
    Entry::Item(
        Item::new("help.reportBug", "报告错误").href(
            "https://github.com/auchovy/vulkara/issues/new?template=bug_report.yml",
        ),
    ),
];

/// 完整的桌面菜单树，顺序与 `DESKTOP_MENU` 一致。
pub static MENUS: &[Menu] = &[
    Menu {
        id: "app",
        label: "Vulkara",
        role: None,
        platforms: Platforms::MACOS,
        items: APP_ITEMS,
    },
    Menu {
        id: "file",
        label: "文件",
        role: None,
        platforms: Platforms::ALL,
        items: FILE_ITEMS,
    },
    Menu {
        id: "edit",
        label: "编辑",
        role: None,
        platforms: Platforms::ALL,
        items: EDIT_ITEMS,
    },
    Menu {
        id: "view",
        label: "视图",
        role: None,
        platforms: Platforms::ALL,
        items: VIEW_ITEMS,
    },
    Menu {
        id: "go",
        label: "转到",
        role: None,
        platforms: Platforms::ALL,
        items: GO_ITEMS,
    },
    Menu {
        id: "window",
        label: "窗口",
        role: Some(Role::WindowMenu),
        platforms: Platforms::ALL,
        items: WINDOW_ITEMS,
    },
    Menu {
        id: "help",
        label: "帮助",
        role: None,
        platforms: Platforms::ALL,
        items: HELP_ITEMS,
    },
];

/// 指定平台上可见的顶层菜单。
pub fn visible_menus(platform: Platform) -> impl Iterator<Item = &'static Menu> {
    MENUS.iter().filter(move |menu| menu.visible_on(platform))
}

/// 标题栏菜单栏平铺的顶层菜单。
pub fn bar_menus(platform: Platform) -> impl Iterator<Item = &'static Menu> {
    visible_menus(platform).filter(|menu| BAR_MENU_IDS.contains(&menu.id))
}

/// 按条目标识查找菜单条目。
pub fn find(key: &str) -> Option<&'static Item> {
    MENUS
        .iter()
        .flat_map(|menu| menu.items.iter())
        .find_map(|entry| match entry {
            Entry::Item(item) if item.key == key => Some(item),
            _ => None,
        })
}

/// 把 GPUI keystroke（如 `ctrl-shift-n`）转成菜单右侧显示的文本（`Ctrl+Shift+N`）。
pub fn accelerator_label(keystroke: &str) -> String {
    let mut rest = keystroke;
    let mut parts = Vec::new();
    loop {
        let modifier = [
            ("cmd-", "Cmd"),
            ("ctrl-", "Ctrl"),
            ("alt-", "Alt"),
            ("shift-", "Shift"),
        ]
        .into_iter()
        .find_map(|(prefix, label)| rest.strip_prefix(prefix).map(|tail| (tail, label)));
        match modifier {
            Some((tail, label)) => {
                parts.push(label.to_string());
                rest = tail;
            }
            None => break,
        }
    }
    let key = if rest.len() == 1 && rest.as_bytes()[0].is_ascii_alphabetic() {
        rest.to_ascii_uppercase()
    } else {
        rest.to_string()
    };
    parts.push(key);
    parts.join("+")
}
