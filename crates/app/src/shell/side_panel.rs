// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 右侧侧面板（对应 `packages/app/src/shell` 的右侧文件树、上下文与检查分区）。
//!
//! 视觉组件位于 [`crate::shell::view::side_panel`]，这里保留实体状态、数据投影与动作接线；
//! 保留无参的 [`render`] 供静态演示调用，实际窗口使用 [`SidePanel`] 实体持有分区
//! 数据模型与展开、选中状态。

use gpui::{AnyElement, Context, Entity, Pixels, Render, Window, prelude::*};

use crate::shell::view::side_panel::{
    CheckItemView, CheckStatusView, ContextCardView, FileRowView, SidePanelAction, SidePanelBody,
    SidePanelTab, SidePanelView,
};
use theme::Theme;

/// 侧面板的顶部分区。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SidePanelSection {
    #[default]
    Files,
    Context,
    Checks,
}

impl SidePanelSection {
    pub const ALL: [Self; 3] = [Self::Files, Self::Context, Self::Checks];

    pub fn label(self) -> &'static str {
        match self {
            Self::Files => "文件",
            Self::Context => "上下文",
            Self::Checks => "检查",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Files => "files",
            Self::Context => "context",
            Self::Checks => "checks",
        }
    }
}

/// 文件树节点：目录或文件。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileNode {
    Directory(DirectoryNode),
    File(FileEntry),
}

impl FileNode {
    pub fn directory(name: impl Into<String>, children: Vec<FileNode>) -> Self {
        Self::Directory(DirectoryNode {
            name: name.into(),
            expanded: true,
            children,
        })
    }

    pub fn file(name: impl Into<String>) -> Self {
        Self::File(FileEntry {
            name: name.into(),
            selected: false,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DirectoryNode {
    pub name: String,
    pub expanded: bool,
    pub children: Vec<FileNode>,
}

impl DirectoryNode {
    pub fn new(name: impl Into<String>, children: Vec<FileNode>) -> Self {
        Self {
            name: name.into(),
            expanded: true,
            children,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileEntry {
    pub name: String,
    pub selected: bool,
}

/// 文件树展平后的一行，供渲染与状态测试使用。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileDisplayRow {
    pub path: Vec<usize>,
    pub depth: usize,
    pub name: String,
    pub directory: bool,
    pub expanded: bool,
    pub selected: bool,
}

/// 上下文摘要。
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct ContextSummary {
    pub model: Option<String>,
    pub usage: Option<String>,
    pub notes: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckStatus {
    Passed,
    Failed,
    Pending,
}

impl CheckStatus {
    pub fn label(self) -> &'static str {
        match self {
            Self::Passed => "通过",
            Self::Failed => "失败",
            Self::Pending => "待检查",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckItem {
    pub label: String,
    pub status: CheckStatus,
}

/// 侧面板数据模型；数据由驱动层注入。
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct SidePanelModel {
    pub section: SidePanelSection,
    pub files: Vec<FileNode>,
    pub context: Option<ContextSummary>,
    pub checks: Vec<CheckItem>,
}

impl SidePanelModel {
    pub fn set_section(&mut self, section: SidePanelSection) -> bool {
        if self.section == section {
            return false;
        }
        self.section = section;
        true
    }

    pub fn toggle_directory(&mut self, path: &[usize]) -> bool {
        let Some(FileNode::Directory(directory)) = node_at_mut(&mut self.files, path) else {
            return false;
        };
        directory.expanded = !directory.expanded;
        true
    }

    /// 仅允许选中文件节点；每次选中会清掉其他文件的选中态。
    pub fn select_file(&mut self, path: &[usize]) -> bool {
        if !matches!(node_at(&self.files, path), Some(FileNode::File(_))) {
            return false;
        }
        clear_selected(&mut self.files);
        let Some(FileNode::File(file)) = node_at_mut(&mut self.files, path) else {
            return false;
        };
        file.selected = true;
        true
    }
}

fn node_at<'a>(nodes: &'a [FileNode], path: &[usize]) -> Option<&'a FileNode> {
    let (first, rest) = path.split_first()?;
    let node = nodes.get(*first)?;
    if rest.is_empty() {
        return Some(node);
    }
    match node {
        FileNode::Directory(directory) => node_at(&directory.children, rest),
        FileNode::File(_) => None,
    }
}

fn node_at_mut<'a>(nodes: &'a mut [FileNode], path: &[usize]) -> Option<&'a mut FileNode> {
    let (first, rest) = path.split_first()?;
    let node = nodes.get_mut(*first)?;
    if rest.is_empty() {
        return Some(node);
    }
    match node {
        FileNode::Directory(directory) => node_at_mut(&mut directory.children, rest),
        FileNode::File(_) => None,
    }
}

fn clear_selected(nodes: &mut [FileNode]) {
    for node in nodes {
        match node {
            FileNode::File(file) => file.selected = false,
            FileNode::Directory(directory) => clear_selected(&mut directory.children),
        }
    }
}

fn walk_visible_file_nodes<'a>(
    nodes: &'a [FileNode],
    prefix: &mut Vec<usize>,
    depth: usize,
    visit: &mut dyn FnMut(&[usize], usize, &'a FileNode),
) {
    for (index, node) in nodes.iter().enumerate() {
        prefix.push(index);
        visit(prefix.as_slice(), depth, node);
        if let FileNode::Directory(directory) = node {
            if directory.expanded {
                walk_visible_file_nodes(&directory.children, prefix, depth + 1, visit);
            }
        }
        prefix.pop();
    }
}

/// 展平可见文件树：折叠目录的子节点不进入列表。
pub fn visible_file_rows(nodes: &[FileNode]) -> Vec<FileDisplayRow> {
    let mut rows = Vec::new();
    let mut prefix = Vec::new();
    walk_visible_file_nodes(nodes, &mut prefix, 0, &mut |path, depth, node| {
        rows.push(match node {
            FileNode::Directory(directory) => FileDisplayRow {
                path: path.to_vec(),
                depth,
                name: directory.name.clone(),
                directory: true,
                expanded: directory.expanded,
                selected: false,
            },
            FileNode::File(file) => FileDisplayRow {
                path: path.to_vec(),
                depth,
                name: file.name.clone(),
                directory: false,
                expanded: false,
                selected: file.selected,
            },
        });
    });
    rows
}

/// 投影借用式渲染行，名字直接借用模型，不复制字符串与路径。
fn project_file_rows(nodes: &[FileNode]) -> Vec<FileRowView<'_>> {
    let mut rows = Vec::new();
    let mut prefix = Vec::new();
    walk_visible_file_nodes(nodes, &mut prefix, 0, &mut |_path, depth, node| {
        rows.push(match node {
            FileNode::Directory(directory) => FileRowView {
                depth,
                name: &directory.name,
                directory: true,
                expanded: directory.expanded,
                loading: false,
                selected: false,
            },
            FileNode::File(file) => FileRowView {
                depth,
                name: &file.name,
                directory: false,
                expanded: false,
                loading: false,
                selected: file.selected,
            },
        });
    });
    rows
}

/// 按可见行下标找回节点路径，只在点击时执行。
fn visible_path_at(nodes: &[FileNode], target: usize) -> Option<Vec<usize>> {
    fn search(
        nodes: &[FileNode],
        prefix: &mut Vec<usize>,
        cursor: &mut usize,
        target: usize,
    ) -> Option<Vec<usize>> {
        for (index, node) in nodes.iter().enumerate() {
            prefix.push(index);
            if *cursor == target {
                let path = prefix.clone();
                prefix.pop();
                return Some(path);
            }
            *cursor += 1;
            if let FileNode::Directory(directory) = node {
                if directory.expanded {
                    if let Some(path) = search(&directory.children, prefix, cursor, target) {
                        prefix.pop();
                        return Some(path);
                    }
                }
            }
            prefix.pop();
        }
        None
    }
    let mut prefix = Vec::new();
    let mut cursor = 0;
    search(nodes, &mut prefix, &mut cursor, target)
}

fn section_tabs() -> [SidePanelTab<'static>; 3] {
    SidePanelSection::ALL.map(|section| SidePanelTab {
        key: section.key(),
        label: section.label(),
        icon: None,
        closable: false,
    })
}

fn active_tab_index(section: SidePanelSection) -> Option<usize> {
    SidePanelSection::ALL
        .iter()
        .position(|candidate| *candidate == section)
}

fn check_views(checks: &[CheckItem]) -> Vec<CheckItemView<'_>> {
    checks
        .iter()
        .map(|item| CheckItemView {
            label: &item.label,
            status: match item.status {
                CheckStatus::Passed => CheckStatusView::Passed,
                CheckStatus::Failed => CheckStatusView::Failed,
                CheckStatus::Pending => CheckStatusView::Pending,
            },
        })
        .collect()
}

fn context_view(context: Option<&ContextSummary>) -> Option<ContextCardView<'_>> {
    context.map(|summary| ContextCardView {
        model: summary.model.as_deref(),
        usage: summary.usage.as_deref(),
        notes: &summary.notes,
    })
}

/// 观察模型变化的侧面板实体。
pub struct SidePanel {
    model: SidePanelModel,
    width: Pixels,
    /// 用户点击面板开关按钮后置位，由根视图观察并折叠侧面板。
    toggle_requested: bool,
    /// 用户点击文件区刷新按钮后置位；数据源在驱动层，根视图取走后再回填模型。
    refresh_requested: bool,
}

impl SidePanel {
    pub fn new(width: Pixels) -> Self {
        Self {
            model: SidePanelModel::default(),
            width,
            toggle_requested: false,
            refresh_requested: false,
        }
    }

    pub fn with_model(model: SidePanelModel, width: Pixels) -> Self {
        Self {
            model,
            width,
            toggle_requested: false,
            refresh_requested: false,
        }
    }

    pub fn model(&self) -> &SidePanelModel {
        &self.model
    }

    pub fn take_toggle_requested(&mut self) -> bool {
        std::mem::take(&mut self.toggle_requested)
    }

    pub fn take_refresh_requested(&mut self) -> bool {
        std::mem::take(&mut self.refresh_requested)
    }

    pub fn set_width(&mut self, width: Pixels, cx: &mut Context<Self>) {
        if self.width == width {
            return;
        }
        self.width = width;
        cx.notify();
    }

    pub fn set_model(&mut self, model: SidePanelModel, cx: &mut Context<Self>) {
        self.model = model;
        cx.notify();
    }

    fn apply_action(&mut self, action: SidePanelAction, cx: &mut Context<Self>) {
        match action {
            SidePanelAction::SelectTab(index) => {
                let Some(section) = SidePanelSection::ALL.get(index).copied() else {
                    return;
                };
                if self.model.set_section(section) {
                    cx.notify();
                }
            }
            SidePanelAction::ToggleDirectory(row) => {
                let Some(path) = visible_path_at(&self.model.files, row) else {
                    return;
                };
                if self.model.toggle_directory(&path) {
                    cx.notify();
                }
            }
            SidePanelAction::SelectFile(row) => {
                let Some(path) = visible_path_at(&self.model.files, row) else {
                    return;
                };
                if self.model.select_file(&path) {
                    cx.notify();
                }
            }
            SidePanelAction::TogglePanel => {
                self.toggle_requested = true;
                cx.notify();
            }
            SidePanelAction::Refresh => {
                self.refresh_requested = true;
                cx.notify();
            }
            // 新建与关闭标签由外层面板宿主接线；当前模型只维护固定三个分区。
            SidePanelAction::CloseTab(_) | SidePanelAction::NewTab => {}
        }
    }
}

impl Default for SidePanel {
    fn default() -> Self {
        Self::new(Theme::light().layout.side_panel_width)
    }
}

impl Render for SidePanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::from_appearance(window.appearance());
        let tabs = section_tabs();
        let rows = project_file_rows(&self.model.files);
        let checks = check_views(&self.model.checks);
        let context = context_view(self.model.context.as_ref());
        let body = match self.model.section {
            SidePanelSection::Files => SidePanelBody::Files(&rows),
            SidePanelSection::Context => SidePanelBody::Context(context),
            SidePanelSection::Checks => SidePanelBody::Checks(&checks),
        };
        let view = SidePanelView {
            width: self.width,
            tabs: &tabs,
            active_tab: active_tab_index(self.model.section),
            body,
            // 当前只有三个固定内置分区，没有可新建的插件标签。
            show_new_tab: false,
            // 根视图尚未消费刷新请求，不展示点了没有反馈的刷新按钮。
            show_refresh: false,
        };
        let this = cx.weak_entity();
        crate::shell::view::side_panel::render(&theme, &view, move |action, _window, cx| {
            let _ = this.update(cx, |this, cx| this.apply_action(action, cx));
        })
    }
}

/// 无交互的静态侧面板，保留原有调用签名。
pub fn render(theme: &Theme) -> AnyElement {
    render_with(theme, &SidePanelModel::default())
}

/// 用给定模型静态渲染侧面板；交互版本使用 [`SidePanel`] 实体。
pub fn render_with(theme: &Theme, model: &SidePanelModel) -> AnyElement {
    let tabs = section_tabs();
    let rows = project_file_rows(&model.files);
    let checks = check_views(&model.checks);
    let context = context_view(model.context.as_ref());
    let body = match model.section {
        SidePanelSection::Files => SidePanelBody::Files(&rows),
        SidePanelSection::Context => SidePanelBody::Context(context),
        SidePanelSection::Checks => SidePanelBody::Checks(&checks),
    };
    let view = SidePanelView {
        width: theme.layout.side_panel_width,
        tabs: &tabs,
        active_tab: active_tab_index(model.section),
        body,
        show_new_tab: false,
        show_refresh: false,
    };
    crate::shell::view::side_panel::render_static(theme, &view).into_any_element()
}

/// 侧面板实体的别名，便于驱动层直接持有它。
pub type SidePanelEntity = Entity<SidePanel>;
