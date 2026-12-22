// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 文件树行视觉，供侧面板文件区与工作区文件树共用，对应 Electron
//! `file-tree.css` 的 `file-tree-v2-row`。

use gpui::{App, Div, FontWeight, Stateful, Transformation, Window, div, prelude::*, px, radians};

use crate::icons::Icon;
use crate::theme::Theme;

use super::{SidePanelAction, attach};

/// 文件树行点击动作；只携带行下标，避免闭包捕获路径字符串。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileTreeAction {
    ToggleDirectory(usize),
    SelectFile(usize),
}

/// 文件树中一行的借用视图；名字直接借用模型，避免每帧复制字符串与路径。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileRowView<'a> {
    pub depth: usize,
    pub name: &'a str,
    pub directory: bool,
    pub expanded: bool,
    pub loading: bool,
    pub selected: bool,
}

/// 渲染带交互回调的文件树行列表；`on_action` 的索引指向 `rows`。
pub fn render_file_rows<F>(theme: &Theme, rows: &[FileRowView<'_>], on_action: F) -> Div
where
    F: Fn(FileTreeAction, &mut Window, &mut App) + Clone + 'static,
{
    render_rows(theme, rows, &Some(on_action))
}

/// 渲染无交互的静态文件树行列表。
pub fn render_file_rows_static(theme: &Theme, rows: &[FileRowView<'_>]) -> Div {
    render_rows(
        theme,
        rows,
        &None::<fn(FileTreeAction, &mut Window, &mut App)>,
    )
}

/// 文件树标题行：标题 + 刷新按钮；静态版本不挂点击回调。
pub fn render_file_tree_header(theme: &Theme, title: &'static str) -> Div {
    header_row(
        theme,
        title,
        &None::<fn(SidePanelAction, &mut Window, &mut App)>,
        true,
    )
}

fn header_row<F>(
    theme: &Theme,
    title: &'static str,
    on_action: &Option<F>,
    show_refresh: bool,
) -> Div
where
    F: Fn(SidePanelAction, &mut Window, &mut App) + Clone + 'static,
{
    div()
        .h(theme.layout.section_height)
        .px_2()
        .flex()
        .items_center()
        .gap(px(4.))
        .text_size(px(12.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme.colors.text_secondary)
        .child(div().min_w(px(0.)).flex_1().child(title))
        .when(show_refresh, |el| {
            el.child(refresh_button(theme, on_action))
        })
}

fn refresh_button<F>(theme: &Theme, on_action: &Option<F>) -> Stateful<Div>
where
    F: Fn(SidePanelAction, &mut Window, &mut App) + Clone + 'static,
{
    let interactive = on_action.is_some();
    let button = div()
        .id("file-tree-refresh")
        .size(px(24.))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(6.))
        .when(interactive, |el| {
            el.hover(|style| style.bg(theme.colors.overlay_hover))
        })
        .child(Icon::Refresh.view(14., theme.colors.icon_secondary));
    attach(button, SidePanelAction::Refresh, on_action)
}

/// 文件树空态（尚无内容或仍在列举）提示。
pub fn render_file_tree_empty(theme: &Theme, message: &str) -> Div {
    div()
        .px(px(8.))
        .py(px(12.))
        .text_size(px(12.))
        .line_height(px(18.))
        .text_color(theme.colors.text_muted)
        .child(message.to_owned())
}

pub(super) fn render_files<F>(
    theme: &Theme,
    rows: &[FileRowView<'_>],
    on_action: &Option<F>,
    show_refresh: bool,
) -> Div
where
    F: Fn(SidePanelAction, &mut Window, &mut App) + Clone + 'static,
{
    let header = header_row(theme, "文件", on_action, show_refresh);
    let content = if rows.is_empty() {
        render_file_tree_empty(theme, "尚未加载工作区文件。")
    } else {
        let mapped = on_action.as_ref().map(|handler| {
            let handler = handler.clone();
            move |action: FileTreeAction, window: &mut Window, app: &mut App| {
                handler(action.into(), window, app);
            }
        });
        match mapped {
            Some(handler) => render_file_rows(theme, rows, handler),
            None => render_file_rows_static(theme, rows),
        }
    };
    div()
        .flex()
        .flex_col()
        .gap(px(2.))
        .child(header)
        .child(content)
}

fn render_rows<F>(theme: &Theme, rows: &[FileRowView<'_>], on_action: &Option<F>) -> Div
where
    F: Fn(FileTreeAction, &mut Window, &mut App) + Clone + 'static,
{
    div().flex().flex_col().gap(px(2.)).children(
        rows.iter()
            .enumerate()
            .map(|(index, row)| file_row(theme, row, index, on_action)),
    )
}

fn file_row<F>(
    theme: &Theme,
    row: &FileRowView<'_>,
    index: usize,
    on_action: &Option<F>,
) -> Stateful<Div>
where
    F: Fn(FileTreeAction, &mut Window, &mut App) + Clone + 'static,
{
    let colors = theme.colors;
    let action = if row.directory {
        FileTreeAction::ToggleDirectory(index)
    } else {
        FileTreeAction::SelectFile(index)
    };
    let interactive = on_action.is_some();
    let row_el = div()
        .id(("file-tree-row", index))
        .h(px(28.))
        .w_full()
        .flex()
        .items_center()
        .gap(px(6.))
        // Electron 文件树行圆角 --radius-sm = 6px，theme 暂未暴露对应 token。
        .rounded(px(6.))
        .pl(px(8.) + theme.layout.sidebar_child_indent * row.depth)
        .pr(px(8.))
        .text_size(px(13.))
        .line_height(px(20.))
        .text_color(if row.selected {
            colors.text_base
        } else {
            colors.text_secondary
        })
        .when(row.selected, |el| el.bg(colors.overlay_pressed))
        .when(!row.selected && interactive, |el| {
            el.hover(|style| style.bg(colors.overlay_hover))
        })
        .child(disclosure(theme, row))
        .child(kind_icon(theme, row))
        .child(
            div()
                .min_w(px(0.))
                .flex_1()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(row.name.to_owned()),
        );
    attach(row_el, action, on_action)
}

/// 目录用向下箭头旋转出折叠态，文件留出同宽空位让名称与目录名称对齐。
fn disclosure(theme: &Theme, row: &FileRowView<'_>) -> Div {
    let slot = div()
        .w(px(12.))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center();
    if !row.directory {
        return slot;
    }
    if row.loading {
        return slot.child(
            div()
                .text_size(px(12.))
                .line_height(px(16.))
                .text_color(theme.colors.text_muted)
                .child("…"),
        );
    }
    let angle = if row.expanded {
        0.
    } else {
        -std::f32::consts::FRAC_PI_2
    };
    slot.child(
        Icon::NewChevronDown
            .view(12., theme.colors.text_muted)
            .with_transformation(Transformation::rotate(radians(angle))),
    )
}

fn kind_icon(theme: &Theme, row: &FileRowView<'_>) -> Div {
    let icon = if row.directory {
        if row.expanded {
            Icon::FolderOpen
        } else {
            Icon::Folder
        }
    } else {
        Icon::FileDocument
    };
    // theme 未单列 --v2-icon-icon-muted，按 widgets 约定取 text_muted。
    let color = if row.selected {
        theme.colors.text_base
    } else {
        theme.colors.text_muted
    };
    div()
        .flex_shrink_0()
        .flex()
        .items_center()
        .child(icon.view(16., color))
}
