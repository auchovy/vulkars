// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 右侧侧面板的基础框架视觉组件，对应 Electron
//! `packages/app/src/runtime/plugin/side-region.tsx` 与 `panel-trigger.tsx`。
//!
//! 组件只接收借用的标签、内容行数据与 [`SidePanelAction`]；分区数据投影和点击动作由
//! app 层负责。为后续插件 tab 预留 [`SidePanelTab`] 与关闭、新建、面板开关动作。

mod checks;
mod context;
mod files;

use gpui::{App, Div, FontWeight, Pixels, Stateful, Window, div, prelude::*, px};

use crate::icons::Icon;
use crate::theme::Theme;

pub use checks::{CheckItemView, CheckStatusView};
pub use context::ContextCardView;
pub use files::{
    FileRowView, FileTreeAction, render_file_rows, render_file_rows_static, render_file_tree_empty,
    render_file_tree_header,
};

/// 顶部标签栏中的一个标签。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SidePanelTab<'a> {
    /// 稳定标签键，供调用方区分内置分区与插件 tab。
    pub key: &'a str,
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
    /// 展开或折叠可见文件树中的目录行，索引指向 `FileRowView` 切片。
    ToggleDirectory(usize),
    /// 选中可见文件树中的文件行，索引指向 `FileRowView` 切片。
    SelectFile(usize),
    /// 请求重新列举当前面板的数据源（文件区为工作区文件树）。
    Refresh,
}

impl From<FileTreeAction> for SidePanelAction {
    fn from(action: FileTreeAction) -> Self {
        match action {
            FileTreeAction::ToggleDirectory(row) => Self::ToggleDirectory(row),
            FileTreeAction::SelectFile(row) => Self::SelectFile(row),
        }
    }
}

/// 当前标签页的主体数据。
pub enum SidePanelBody<'a> {
    Files(&'a [FileRowView<'a>]),
    Context(Option<ContextCardView<'a>>),
    Checks(&'a [CheckItemView<'a>]),
    /// 没有选中标签或插件尚未提供内容时的占位文案。
    Empty(&'a str),
}

/// 侧面板视图数据；所有文本与切片都借用自调用方模型。
pub struct SidePanelView<'a> {
    /// 面板宽度。
    pub width: Pixels,
    pub tabs: &'a [SidePanelTab<'a>],
    /// 当前选中标签在 `tabs` 中的下标；`None` 时展示空态。
    pub active_tab: Option<usize>,
    pub body: SidePanelBody<'a>,
    /// 宿主能处理新建标签时才显示标签栏末尾的加号。
    pub show_new_tab: bool,
    /// 宿主能处理刷新请求时才显示文件区标题行的刷新按钮。
    pub show_refresh: bool,
}

/// 渲染可交互侧面板；`on_action` 在点击时收到动作，事件边界只持有
/// 它捕获的轻量实体或小 id。
pub fn render<F>(theme: &Theme, view: &SidePanelView<'_>, on_action: F) -> Div
where
    F: Fn(SidePanelAction, &mut Window, &mut App) + Clone + 'static,
{
    render_inner(theme, view, Some(on_action))
}

/// 渲染无交互的静态侧面板，供未挂接面板实体的调用方使用。
pub fn render_static(theme: &Theme, view: &SidePanelView<'_>) -> Div {
    render_inner(
        theme,
        view,
        None::<fn(SidePanelAction, &mut Window, &mut App)>,
    )
}

fn render_inner<F>(theme: &Theme, view: &SidePanelView<'_>, on_action: Option<F>) -> Div
where
    F: Fn(SidePanelAction, &mut Window, &mut App) + Clone + 'static,
{
    div()
        .w(view.width)
        .h_full()
        .flex_shrink_0()
        .flex()
        .flex_col()
        .bg(theme.colors.main_bg)
        .border_l_1()
        .border_color(theme.colors.border_strong)
        .child(tab_strip(theme, view, &on_action))
        .child(scroll_body(theme, view, &on_action))
}

fn tab_strip<F>(theme: &Theme, view: &SidePanelView<'_>, on_action: &Option<F>) -> Div
where
    F: Fn(SidePanelAction, &mut Window, &mut App) + Clone + 'static,
{
    div()
        .h(theme.layout.panel_head_height)
        .w_full()
        .flex_shrink_0()
        .flex()
        .items_center()
        .gap(px(8.))
        .bg(theme.colors.main_bg)
        .border_b_1()
        .border_color(theme.colors.border_base)
        .child(
            div()
                .h(theme.layout.panel_head_height)
                .min_w(px(0.))
                .flex_1()
                .flex()
                .items_center()
                .justify_end()
                .gap(px(8.))
                .pl(px(12.))
                .pb(theme.layout.titlebar_views_height)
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
        .text_size(px(13.))
        .line_height(px(20.))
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
        .h(theme.layout.panel_head_height)
        .flex_shrink_0()
        .flex()
        .items_center()
        .gap(px(8.))
        .pr(px(20.))
        .pb(theme.layout.titlebar_views_height)
        .child(attach(button, SidePanelAction::TogglePanel, on_action))
}

fn scroll_body<F>(theme: &Theme, view: &SidePanelView<'_>, on_action: &Option<F>) -> Stateful<Div>
where
    F: Fn(SidePanelAction, &mut Window, &mut App) + Clone + 'static,
{
    let content = match (view.active_tab, &view.body) {
        (Some(_), SidePanelBody::Files(rows)) => {
            files::render_files(theme, rows, on_action, view.show_refresh)
        }
        (Some(_), SidePanelBody::Context(summary)) => {
            context::render_context(theme, summary.as_ref())
        }
        (Some(_), SidePanelBody::Checks(items)) => checks::render_checks(theme, items),
        (_, SidePanelBody::Empty(message)) => empty_pane(theme, message),
        (None, _) => empty_pane(theme, "选择要打开的文件"),
    };
    div()
        .id("side-panel-scroll")
        .flex_1()
        .min_h(px(0.))
        .w_full()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .px(px(8.))
        .pt(px(4.))
        .pb(px(12.))
        .child(content)
}

fn empty_hint(theme: &Theme, text: &str) -> Div {
    files::render_file_tree_empty(theme, text)
}

fn empty_pane(theme: &Theme, message: &str) -> Div {
    div()
        .flex_1()
        .flex()
        .items_center()
        .justify_center()
        .px(px(24.))
        .py(px(16.))
        .text_size(px(13.))
        .line_height(px(20.))
        .text_color(theme.colors.text_secondary)
        .child(message.to_owned())
}

fn attach<A, F>(element: Stateful<Div>, action: A, on_action: &Option<F>) -> Stateful<Div>
where
    A: Copy + 'static,
    F: Fn(A, &mut Window, &mut App) + Clone + 'static,
{
    let Some(handler) = on_action.as_ref().cloned() else {
        return element;
    };
    element.cursor_pointer().on_click(move |_, window, cx| {
        // 子元素（如关闭按钮）先处理点击，不让事件继续冒泡到外层标签。
        cx.stop_propagation();
        handler(action, window, cx);
    })
}
