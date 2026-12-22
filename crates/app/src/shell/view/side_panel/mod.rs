// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 右侧侧面板视觉组件：顶部标签栏与新标签页内容区，另含工作区
//! 文件树共用的行视觉（`files`）。
//!
//! 非 Windows 上右侧面板从窗口顶部开始，头部高度与会话标题栏一致，左侧
//! 1px 分界线与标题栏右侧占位段对齐，视觉上是一块完整面板。为后续插件标签
//! 页预留 [`SidePanelTab`] 与关闭、新建、面板开关动作。

mod files;

use gpui::{App, Div, FontWeight, Pixels, Stateful, Window, div, prelude::*, px};

use crate::shell::view::titlebar::SESSION_HEADER_PADDING;
use theme::{Theme, ui_rem};
use ui::icons::Icon;

pub use files::{
    FileRowView, FileTreeAction, render_file_rows, render_file_rows_static, render_file_tree_empty,
    render_file_tree_header,
};

/// 顶部标签栏中的一个标签。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SidePanelTab<'a> {
    pub label: &'a str,
    pub icon: Option<Icon>,
    pub closable: bool,
}

/// 侧面板点击动作；只携带索引，避免闭包捕获字符串或路径。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidePanelAction {
    /// 切换到 `tabs` 中对应下标的标签。
    SelectTab(usize),
    /// 关闭对应标签。
    CloseTab(usize),
    /// 通过标签栏末尾的加号新建标签。
    NewTab,
    /// 通过头部右侧按钮收起面板。
    TogglePanel,
}

/// 侧面板视图数据；所有文本都借用自调用方模型。
pub struct SidePanelView<'a> {
    pub tabs: &'a [SidePanelTab<'a>],
    /// 当前选中标签在 `tabs` 中的下标；`None` 时展示空态。
    pub active_tab: Option<usize>,
    /// 宿主能处理新建标签时才显示标签栏末尾的加号。
    pub show_new_tab: bool,
}

/// 渲染可交互侧面板；`on_action` 在点击时收到动作，事件边界只持有
/// 它捕获的轻量实体或小 id。
pub fn render<F>(theme: &Theme, view: &SidePanelView<'_>, on_action: F) -> Div
where
    F: Fn(SidePanelAction, &mut Window, &mut App) + Clone + 'static,
{
    render_inner(theme, view, Some(on_action))
}

fn render_inner<F>(theme: &Theme, view: &SidePanelView<'_>, on_action: Option<F>) -> Div
where
    F: Fn(SidePanelAction, &mut Window, &mut App) + Clone + 'static,
{
    div()
        .w_full()
        .h_full()
        .flex()
        .flex_col()
        .bg(theme.colors.main_bg)
        .child(tab_strip(theme, view, &on_action))
        .child(new_tab_body(theme))
}

/// 头部高度：非 Windows 面板从窗口顶部开始，与标题栏同高；Windows 从
/// 标题栏下方开始，与工作区面板头部同高。
fn header_height(theme: &Theme) -> Pixels {
    if cfg!(target_os = "windows") {
        theme.layout.panel_head_height
    } else {
        theme.layout.titlebar_session_height
    }
}

/// 标签居中对齐到标题行，底部留出视图标签行的位置。
fn tabs_bottom_padding(theme: &Theme) -> Pixels {
    if cfg!(target_os = "windows") {
        theme.layout.titlebar_views_height
    } else {
        // 会话标题行高 44px，其余 4px 间隔加 26px 视图标签行留在底部。
        theme.layout.titlebar_session_height - px(44.)
    }
}

fn tab_strip<F>(theme: &Theme, view: &SidePanelView<'_>, on_action: &Option<F>) -> Div
where
    F: Fn(SidePanelAction, &mut Window, &mut App) + Clone + 'static,
{
    let height = header_height(theme);
    div()
        .h(height)
        .w_full()
        .flex_shrink_0()
        .flex()
        .items_center()
        .gap(px(8.))
        .bg(theme.colors.main_bg)
        .child(
            div()
                .h(height)
                .min_w(px(0.))
                .flex_1()
                .flex()
                .items_center()
                .justify_start()
                .gap(px(8.))
                .pl(px(12.))
                .pb(tabs_bottom_padding(theme))
                .overflow_hidden()
                .children(view.tabs.iter().enumerate().map(|(index, tab)| {
                    let selected = view.active_tab == Some(index);
                    tab_pill(theme, tab, index, selected, on_action)
                }))
                .when(view.show_new_tab, |el| {
                    el.child(new_tab_button(theme, on_action))
                }),
        )
        .child(panel_action(theme, on_action))
}

fn tab_pill<F>(
    theme: &Theme,
    tab: &SidePanelTab<'_>,
    index: usize,
    selected: bool,
    on_action: &Option<F>,
) -> Stateful<Div>
where
    F: Fn(SidePanelAction, &mut Window, &mut App) + Clone + 'static,
{
    let colors = theme.colors;
    let text_color = if selected {
        colors.text_base
    } else {
        colors.text_secondary
    };
    let icon_color = if selected {
        colors.text_base
    } else {
        colors.text_secondary
    };
    let interactive = on_action.is_some();
    // Electron 选中胶囊高 28、圆角 8；有 20px 关闭按钮时右内边距收窄到 4。
    let pill = div()
        .id(("side-panel-tab", index))
        .h(px(28.))
        .min_w(px(0.))
        .flex_shrink(1.)
        .flex()
        .items_center()
        .gap(px(8.))
        .rounded(theme.layout.radius_row)
        .pl(px(10.))
        .pr(if tab.closable { px(4.) } else { px(10.) })
        .text_size(ui_rem(13.))
        .line_height(ui_rem(20.))
        .font_weight(FontWeight::NORMAL)
        .text_color(text_color)
        .when(selected, |el| el.bg(colors.raised_bg))
        .when(!selected && interactive, |el| {
            el.hover(move |style| style.bg(colors.overlay_hover).text_color(colors.text_base))
        })
        .when_some(tab.icon, |el, icon| {
            el.child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .child(icon.view(16., icon_color)),
            )
        })
        .child(
            div()
                .min_w(px(0.))
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(tab.label.to_owned()),
        )
        .when(tab.closable, |el| {
            el.child(close_button(theme, index, on_action))
        });
    attach(pill, SidePanelAction::SelectTab(index), on_action)
}

fn close_button<F>(theme: &Theme, index: usize, on_action: &Option<F>) -> Stateful<Div>
where
    F: Fn(SidePanelAction, &mut Window, &mut App) + Clone + 'static,
{
    let interactive = on_action.is_some();
    let button = div()
        .id(("side-panel-tab-close", index))
        // Electron 关闭按钮左侧 -4px 抵消 8px 间距的一半。
        .ml(px(-4.))
        .size(px(20.))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .rounded(theme.layout.radius_row)
        .when(interactive, |el| {
            el.hover(|style| style.bg(theme.colors.overlay_hover))
        })
        .child(Icon::XmarkSmall.view(14., theme.colors.text_muted));
    attach(button, SidePanelAction::CloseTab(index), on_action)
}

fn new_tab_button<F>(theme: &Theme, on_action: &Option<F>) -> Stateful<Div>
where
    F: Fn(SidePanelAction, &mut Window, &mut App) + Clone + 'static,
{
    let interactive = on_action.is_some();
    let button = div()
        .id("side-panel-new-tab")
        .size(px(28.))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .rounded(theme.layout.radius_row)
        .when(interactive, |el| {
            el.hover(|style| style.bg(theme.colors.overlay_hover))
        })
        .child(Icon::NewPlus.view(16., theme.colors.text_muted));
    attach(button, SidePanelAction::NewTab, on_action)
}

fn panel_action<F>(theme: &Theme, on_action: &Option<F>) -> Div
where
    F: Fn(SidePanelAction, &mut Window, &mut App) + Clone + 'static,
{
    let interactive = on_action.is_some();
    let height = header_height(theme);
    let button = div()
        .id("side-panel-toggle")
        .size(px(28.))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .rounded(theme.layout.radius_row)
        .when(interactive, |el| {
            el.hover(|style| style.bg(theme.colors.hover_bg))
        })
        .child(Icon::LayoutRightFull.view(16., theme.colors.icon_secondary));
    div()
        .h(height)
        .flex_shrink_0()
        .flex()
        .items_center()
        .gap(px(8.))
        .pr(px(SESSION_HEADER_PADDING))
        .pb(tabs_bottom_padding(theme))
        .child(attach(button, SidePanelAction::TogglePanel, on_action))
}

/// 新标签页占位内容：标签模型只保留启动页，面板类型后续再接入。
fn new_tab_body(theme: &Theme) -> Div {
    div()
        .flex_1()
        .min_h(px(0.))
        .w_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(8.))
        .px(px(24.))
        .py(px(24.))
        .child(
            div()
                .size(px(44.))
                .rounded_full()
                .bg(theme.colors.raised_bg)
                .flex()
                .items_center()
                .justify_center()
                .child(Icon::NewPlus.view(20., theme.colors.icon_secondary)),
        )
        .child(
            div()
                .text_size(ui_rem(14.))
                .line_height(ui_rem(20.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.colors.text_base)
                .child("新标签页"),
        )
        .child(
            div()
                .text_size(ui_rem(12.))
                .line_height(ui_rem(18.))
                .text_color(theme.colors.text_muted)
                .child("文件、上下文和终端等面板将在这里打开。"),
        )
}

fn attach<A, F>(element: Stateful<Div>, action: A, on_action: &Option<F>) -> Stateful<Div>
where
    A: Copy + 'static,
    F: Fn(A, &mut Window, &mut App) + Clone + 'static,
{
    let Some(handler) = on_action.as_ref().cloned() else {
        return element;
    };
    element.on_click(move |_, window, cx| {
        // 子元素（如关闭按钮）先处理点击，不让事件继续冒泡到外层标签。
        cx.stop_propagation();
        handler(action, window, cx);
    })
}
