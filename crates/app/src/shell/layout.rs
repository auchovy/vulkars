// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 壳层布局状态（对应 `packages/app/src/shell/state/layout.tsx`）。
//!
//! 只保存界面排布偏好：侧栏开合与宽度、侧面板、文件树、会话区宽度、底部停靠，
//! 以及每个会话视图的分区状态。本模块不依赖 GPUI，存储键与 Electron 的
//! `layout` 一致（`sidebar`、`review`、`fileTree`、`session` 等），便于主 agent
//! 接到 `runtime::persistence`。

use std::collections::BTreeMap;

use serde_json::{Map, Value, json};

use crate::navigation::Route;

pub const DEFAULT_SIDEBAR_WIDTH: f32 = 344.;
pub const MIN_SIDEBAR_WIDTH: f32 = 220.;
pub const MAX_SIDEBAR_WIDTH: f32 = 480.;
pub const DEFAULT_SIDE_PANEL_WIDTH: f32 = 320.;
pub const MIN_SIDE_PANEL_WIDTH: f32 = 240.;
pub const MAX_SIDE_PANEL_WIDTH: f32 = 560.;
pub const DEFAULT_FILE_TREE_WIDTH: f32 = 200.;
pub const DEFAULT_SESSION_WIDTH: f32 = 600.;
pub const DEFAULT_DOCK_HEIGHT: f32 = 280.;
pub const DEFAULT_SPLIT_RATIO: f32 = 0.5;

/// 侧栏宽度夹在 220..=480 之间并取偶数像素，对应 `shell.tsx` 的
/// `sidebarSize` 与 `writeSidebarWidth`。
pub fn clamp_sidebar_width(width: f32) -> f32 {
    clamp_width(
        width,
        MIN_SIDEBAR_WIDTH,
        MAX_SIDEBAR_WIDTH,
        DEFAULT_SIDEBAR_WIDTH,
    )
}

/// 右侧面板宽度夹在 240..=560 之间并取偶数像素。
pub fn clamp_side_panel_width(width: f32) -> f32 {
    clamp_width(
        width,
        MIN_SIDE_PANEL_WIDTH,
        MAX_SIDE_PANEL_WIDTH,
        DEFAULT_SIDE_PANEL_WIDTH,
    )
}

fn clamp_width(width: f32, min: f32, max: f32, fallback: f32) -> f32 {
    if !width.is_finite() {
        return fallback;
    }
    let clamped = width.clamp(min, max);
    (clamped / 2.).round() * 2.
}

/// 可拖动的宽度调整目标。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResizeTarget {
    Sidebar,
    SidePanel,
}

/// 一次宽度拖动会话的起始快照。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ResizeDrag {
    pub target: ResizeTarget,
    pub start_x: f32,
    pub start_width: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileTreeTab {
    Changes,
    All,
}

impl FileTreeTab {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Changes => "changes",
            Self::All => "all",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "changes" => Some(Self::Changes),
            "all" => Some(Self::All),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SidebarLayout {
    pub opened: bool,
    pub width: f32,
    /// 每个工作区路径是否展开；旧版本用 `workspacesDefault` 覆盖全部。
    pub workspaces: BTreeMap<String, bool>,
    pub workspaces_default: bool,
}

impl Default for SidebarLayout {
    fn default() -> Self {
        Self {
            opened: false,
            width: DEFAULT_SIDEBAR_WIDTH,
            workspaces: BTreeMap::new(),
            workspaces_default: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ReviewLayout {
    pub panel_opened: bool,
}

impl Default for ReviewLayout {
    fn default() -> Self {
        Self {
            panel_opened: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct FileTreeLayout {
    pub opened: bool,
    pub width: f32,
    pub tab: FileTreeTab,
}

impl Default for FileTreeLayout {
    fn default() -> Self {
        Self {
            opened: false,
            width: DEFAULT_FILE_TREE_WIDTH,
            tab: FileTreeTab::Changes,
        }
    }
}

/// 底部停靠区（终端/底栏）的持久化高度与开合。
#[derive(Clone, Debug, PartialEq)]
pub struct TerminalLayout {
    pub opened: bool,
    pub height: f32,
}

impl Default for TerminalLayout {
    fn default() -> Self {
        Self {
            opened: false,
            height: DEFAULT_DOCK_HEIGHT,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct HomeSelection {
    pub server: Option<String>,
    pub directory: Option<String>,
}

/// 会话视图上方显示的内容：对话、占位的上下文面板，或插件视图。
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum MainView {
    #[default]
    Chat,
    Context,
    Plugin(String),
}

impl MainView {
    /// 读取存储值；空值或未知内容按默认对话视图处理。
    pub fn from_stored(raw: Option<&str>) -> Self {
        match raw {
            Some("context") => Self::Context,
            Some(value) if !value.is_empty() && value != "chat" => Self::Plugin(value.to_string()),
            _ => Self::Chat,
        }
    }

    pub fn as_str(&self) -> String {
        match self {
            Self::Chat => "chat".to_string(),
            Self::Context => "context".to_string(),
            Self::Plugin(value) => value.clone(),
        }
    }
}

/// 单个会话视图（标签所在区域）的分区状态，对应 `TabRegions`。
#[derive(Clone, Debug, PartialEq)]
pub struct SessionRegionState {
    pub side_opened: bool,
    pub bottom_opened: bool,
    pub session_width: Option<f32>,
    pub bottom_height: Option<f32>,
    pub split_ratio: Option<f32>,
    pub main_view: MainView,
}

impl Default for SessionRegionState {
    fn default() -> Self {
        Self {
            side_opened: false,
            bottom_opened: false,
            session_width: None,
            bottom_height: None,
            split_ratio: None,
            main_view: MainView::Chat,
        }
    }
}

impl SessionRegionState {
    pub fn session_width(&self) -> f32 {
        self.session_width
            .filter(|width| width.is_finite())
            .unwrap_or(DEFAULT_SESSION_WIDTH)
    }

    pub fn bottom_height(&self) -> f32 {
        self.bottom_height
            .filter(|height| height.is_finite())
            .unwrap_or(DEFAULT_DOCK_HEIGHT)
    }

    pub fn split_ratio(&self) -> f32 {
        self.split_ratio
            .filter(|ratio| ratio.is_finite())
            .unwrap_or(DEFAULT_SPLIT_RATIO)
    }

    /// 用户拖动过会话分隔线，宽度不再采用默认值。
    pub fn resized(&self) -> bool {
        self.session_width.is_some_and(f32::is_finite)
    }

    pub fn toggle_side(&mut self) -> bool {
        self.side_opened = !self.side_opened;
        self.side_opened
    }

    pub fn set_side_opened(&mut self, opened: bool) {
        self.side_opened = opened;
    }

    pub fn set_bottom_opened(&mut self, opened: bool) {
        self.bottom_opened = opened;
    }

    pub fn set_session_width(&mut self, width: f32) {
        if width.is_finite() && width > 0. {
            self.session_width = Some(width);
        }
    }

    pub fn set_bottom_height(&mut self, height: f32) {
        if height.is_finite() && height > 0. {
            self.bottom_height = Some(height);
        }
    }

    pub fn set_split_ratio(&mut self, ratio: f32) {
        if ratio.is_finite() {
            self.split_ratio = Some(ratio.clamp(0., 1.));
        }
    }

    pub fn set_main_view(&mut self, view: MainView) {
        self.main_view = view;
    }
}

/// 壳层布局状态，对应 `layoutSchema` 中界面排布部分。
#[derive(Clone, Debug, PartialEq)]
pub struct LayoutState {
    pub sidebar: SidebarLayout,
    pub terminal: TerminalLayout,
    pub review: ReviewLayout,
    pub file_tree: FileTreeLayout,
    pub session_width: f32,
    pub side_panel_width: f32,
    /// 当前进行中的宽度拖动；未拖动时为 None。
    pub resize: Option<ResizeDrag>,
    /// 由插件面板自定宽度的侧区宽度，键为 `${plugin}:${panel}`。
    pub panel_widths: BTreeMap<String, f32>,
    pub mobile_sidebar_opened: bool,
    pub home: HomeSelection,
}

impl Default for LayoutState {
    fn default() -> Self {
        Self::with_server(None)
    }
}

impl LayoutState {
    /// 初始布局；对应 `initialLayout(server)`，只保留传入的服务器选择。
    pub fn with_server(server: Option<&str>) -> Self {
        Self {
            sidebar: SidebarLayout::default(),
            terminal: TerminalLayout::default(),
            review: ReviewLayout::default(),
            file_tree: FileTreeLayout::default(),
            session_width: DEFAULT_SESSION_WIDTH,
            side_panel_width: DEFAULT_SIDE_PANEL_WIDTH,
            resize: None,
            panel_widths: BTreeMap::new(),
            mobile_sidebar_opened: false,
            home: HomeSelection {
                server: server.map(str::to_string),
                directory: None,
            },
        }
    }

    pub fn sidebar_opened(&self) -> bool {
        self.sidebar.opened
    }

    pub fn set_sidebar_opened(&mut self, opened: bool) {
        self.sidebar.opened = opened;
    }

    pub fn toggle_sidebar(&mut self) -> bool {
        self.sidebar.opened = !self.sidebar.opened;
        self.sidebar.opened
    }

    pub fn set_sidebar_width(&mut self, width: f32) {
        self.sidebar.width = clamp_sidebar_width(width);
    }

    pub fn set_side_panel_width(&mut self, width: f32) {
        self.side_panel_width = clamp_side_panel_width(width);
    }

    /// 记录拖动起点与起始宽度。
    pub fn begin_resize(&mut self, target: ResizeTarget, start_x: f32) {
        let start_width = match target {
            ResizeTarget::Sidebar => self.sidebar.width,
            ResizeTarget::SidePanel => self.side_panel_width,
        };
        self.resize = Some(ResizeDrag {
            target,
            start_x,
            start_width,
        });
    }

    /// 拖动中按当前横坐标更新宽度；宽度实际变化时返回 true。
    pub fn update_resize(&mut self, x: f32) -> bool {
        let Some(drag) = self.resize else {
            return false;
        };
        let delta = x - drag.start_x;
        match drag.target {
            ResizeTarget::Sidebar => {
                let next = clamp_sidebar_width(drag.start_width + delta);
                if next == self.sidebar.width {
                    return false;
                }
                self.sidebar.width = next;
            }
            ResizeTarget::SidePanel => {
                let next = clamp_side_panel_width(drag.start_width - delta);
                if next == self.side_panel_width {
                    return false;
                }
                self.side_panel_width = next;
            }
        }
        true
    }

    /// 结束当前宽度拖动；此前确有拖动时返回 true。
    pub fn end_resize(&mut self) -> bool {
        self.resize.take().is_some()
    }

    /// 当前正在拖动的目标，用于高亮对应手柄。
    pub fn resize_target(&self) -> Option<ResizeTarget> {
        self.resize.map(|drag| drag.target)
    }

    pub fn panel_opened(&self) -> bool {
        self.review.panel_opened
    }

    pub fn set_panel_opened(&mut self, opened: bool) {
        self.review.panel_opened = opened;
    }

    pub fn toggle_panel(&mut self) -> bool {
        self.review.panel_opened = !self.review.panel_opened;
        self.review.panel_opened
    }

    pub fn file_tree_opened(&self) -> bool {
        self.file_tree.opened
    }

    pub fn toggle_file_tree(&mut self) -> bool {
        self.file_tree.opened = !self.file_tree.opened;
        self.file_tree.opened
    }

    pub fn set_file_tree_width(&mut self, width: f32) {
        if width.is_finite() && width > 0. {
            self.file_tree.width = width;
        }
    }

    pub fn toggle_terminal(&mut self) -> bool {
        self.terminal.opened = !self.terminal.opened;
        self.terminal.opened
    }

    pub fn set_bottom_height(&mut self, height: f32) {
        if height.is_finite() && height > 0. {
            self.terminal.height = height;
        }
    }

    pub fn set_session_width(&mut self, width: f32) {
        if width.is_finite() && width > 0. {
            self.session_width = width;
        }
    }

    pub fn set_panel_width(&mut self, panel: &str, width: f32) {
        if width.is_finite() && width > 0. {
            self.panel_widths.insert(panel.to_string(), width);
        }
    }

    pub fn panel_width(&self, panel: &str) -> Option<f32> {
        self.panel_widths.get(panel).copied()
    }

    pub fn toggle_mobile_sidebar(&mut self) -> bool {
        self.mobile_sidebar_opened = !self.mobile_sidebar_opened;
        self.mobile_sidebar_opened
    }

    pub fn hide_mobile_sidebar(&mut self) {
        self.mobile_sidebar_opened = false;
    }

    pub fn set_home_selection(&mut self, server: Option<&str>, directory: Option<&str>) {
        self.home = HomeSelection {
            server: server.map(str::to_string),
            directory: directory.map(str::to_string),
        };
    }

    /// 当前路由下侧栏是否显示：设置页占满整窗，其余页面跟随开合状态。
    pub fn sidebar_visible_on(&self, route: &Route) -> bool {
        self.sidebar.opened && !matches!(route, Route::Settings { .. })
    }

    /// 当前路由下右侧面板是否显示：面板属于会话，离开会话路由后隐藏。
    pub fn side_panel_visible_on(&self, route: &Route) -> bool {
        self.review.panel_opened && matches!(route, Route::Session { .. })
    }

    /// 从存储值恢复布局并执行 Electron 的旧格式迁移：
    /// `sidebar.workspaces` 布尔值改为 `workspacesDefault`；缺少 `tab` 的
    /// `fileTree` 视为旧文件树并恢复默认宽度；`review` 缺少 `panelOpened`
    /// 时沿用 `fileTree.opened`。
    pub fn decode(value: &Value) -> Self {
        let mut state = Self::default();
        let Some(root) = value.as_object() else {
            return state;
        };

        if let Some(sidebar) = root.get("sidebar").and_then(Value::as_object) {
            read_sidebar(&mut state.sidebar, sidebar);
        }

        let file_tree = root.get("fileTree").and_then(Value::as_object);
        let legacy_file_tree = file_tree.is_some_and(|tree| !tree.contains_key("tab"));
        if let Some(tree) = file_tree {
            read_file_tree(&mut state.file_tree, tree, legacy_file_tree);
        }

        if let Some(review) = root.get("review").and_then(Value::as_object) {
            state.review.panel_opened = review
                .get("panelOpened")
                .and_then(Value::as_bool)
                .or_else(|| {
                    file_tree
                        .and_then(|tree| tree.get("opened"))
                        .and_then(Value::as_bool)
                })
                .unwrap_or(false);
        }

        if let Some(terminal) = root.get("terminal").and_then(Value::as_object) {
            if let Some(opened) = terminal.get("opened").and_then(Value::as_bool) {
                state.terminal.opened = opened;
            }
            if let Some(height) = positive(terminal.get("height")) {
                state.terminal.height = height;
            }
        }

        if let Some(session) = root.get("session").and_then(Value::as_object) {
            if let Some(width) = positive(session.get("width")) {
                state.session_width = width;
            }
        }

        if let Some(widths) = root.get("panelWidths").and_then(Value::as_object) {
            state.panel_widths = widths
                .iter()
                .filter_map(|(key, value)| positive(Some(value)).map(|width| (key.clone(), width)))
                .collect();
        }

        if let Some(opened) = root
            .get("mobileSidebar")
            .and_then(Value::as_object)
            .and_then(|sidebar| sidebar.get("opened"))
            .and_then(Value::as_bool)
        {
            state.mobile_sidebar_opened = opened;
        }

        if let Some(selection) = root
            .get("home")
            .and_then(Value::as_object)
            .and_then(|home| home.get("selection"))
            .and_then(Value::as_object)
        {
            state.home = HomeSelection {
                server: selection
                    .get("server")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                directory: selection
                    .get("directory")
                    .and_then(Value::as_str)
                    .map(str::to_string),
            };
        }

        state
    }

    /// 写回存储值；字段名与 `layoutSchema` 保持兼容。
    pub fn encode(&self) -> Value {
        let mut root = Map::new();

        let mut sidebar = Map::new();
        sidebar.insert("opened".into(), self.sidebar.opened.into());
        sidebar.insert("width".into(), self.sidebar.width.into());
        sidebar.insert(
            "workspaces".into(),
            self.sidebar
                .workspaces
                .iter()
                .map(|(key, value)| (key.clone(), (*value).into()))
                .collect::<Map<_, _>>()
                .into(),
        );
        sidebar.insert(
            "workspacesDefault".into(),
            self.sidebar.workspaces_default.into(),
        );
        root.insert("sidebar".into(), sidebar.into());

        root.insert(
            "terminal".into(),
            json!({ "height": self.terminal.height, "opened": self.terminal.opened }),
        );
        root.insert(
            "review".into(),
            json!({ "panelOpened": self.review.panel_opened }),
        );
        root.insert(
            "fileTree".into(),
            json!({
                "opened": self.file_tree.opened,
                "width": self.file_tree.width,
                "tab": self.file_tree.tab.as_str(),
            }),
        );
        root.insert("session".into(), json!({ "width": self.session_width }));
        root.insert(
            "panelWidths".into(),
            self.panel_widths
                .iter()
                .map(|(key, value)| (key.clone(), (*value).into()))
                .collect::<Map<_, _>>()
                .into(),
        );
        root.insert(
            "mobileSidebar".into(),
            json!({ "opened": self.mobile_sidebar_opened }),
        );

        let mut selection = Map::new();
        if let Some(server) = &self.home.server {
            selection.insert("server".into(), server.clone().into());
        }
        if let Some(directory) = &self.home.directory {
            selection.insert("directory".into(), directory.clone().into());
        }
        root.insert("home".into(), json!({ "selection": selection }));

        Value::Object(root)
    }
}

fn read_sidebar(sidebar: &mut SidebarLayout, raw: &Map<String, Value>) {
    if let Some(opened) = raw.get("opened").and_then(Value::as_bool) {
        sidebar.opened = opened;
    }
    if let Some(width) = positive(raw.get("width")) {
        sidebar.width = width;
    }
    let legacy_workspaces = match raw.get("workspaces") {
        Some(Value::Bool(default)) => {
            // 旧格式把工作区展开状态存成单个布尔；迁移时覆盖默认值并清空记录。
            sidebar.workspaces.clear();
            sidebar.workspaces_default = *default;
            true
        }
        Some(Value::Object(map)) => {
            sidebar.workspaces = map
                .iter()
                .filter_map(|(key, value)| value.as_bool().map(|flag| (key.clone(), flag)))
                .collect();
            false
        }
        _ => false,
    };
    if !legacy_workspaces {
        if let Some(default) = raw.get("workspacesDefault").and_then(Value::as_bool) {
            sidebar.workspaces_default = default;
        }
    }
}

fn read_file_tree(tree: &mut FileTreeLayout, raw: &Map<String, Value>, legacy: bool) {
    if legacy {
        // 旧文件树没有 tab 字段：迁移时视为已打开，并把废弃的默认宽度 260 收回。
        let width = positive(raw.get("width")).unwrap_or(DEFAULT_FILE_TREE_WIDTH);
        tree.opened = true;
        tree.width = if width == 260. {
            DEFAULT_FILE_TREE_WIDTH
        } else {
            width
        };
        tree.tab = FileTreeTab::Changes;
        return;
    }
    if let Some(opened) = raw.get("opened").and_then(Value::as_bool) {
        tree.opened = opened;
    }
    if let Some(width) = positive(raw.get("width")) {
        tree.width = width;
    }
    if let Some(tab) = raw.get("tab").and_then(Value::as_str) {
        if let Some(tab) = FileTreeTab::parse(tab) {
            tree.tab = tab;
        }
    }
}

fn positive(value: Option<&Value>) -> Option<f32> {
    value
        .and_then(Value::as_f64)
        .map(|number| number as f32)
        .filter(|number| number.is_finite() && *number > 0.)
}
