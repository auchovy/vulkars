// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 首页项目侧栏视觉组件，对应 Electron 首页左侧服务器分组、项目列表与
//! 本机草稿入口。
//!
//! 组件只接收借用式视图数据与 [`SidebarAction`]，不感知服务器、项目模型；
//! 数据投影和动作到首页状态的映射由 app 层负责。

use gpui::{
    AnyElement, App, ClickEvent, Div, FontWeight, SharedString, Stateful, Window, div, prelude::*,
    px,
};

use crate::theme::Theme;
use crate::widgets::{list_row, popover};

/// 首页侧栏点击动作；索引指向传入 [`SidebarView`] 的对应切片。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidebarAction {
    AddProject,
    ToggleServer(usize),
    SelectProject { server: usize, project: usize },
    ToggleProjectMenu { server: usize, project: usize },
    ProjectMenuItem {
        server: usize,
        project: usize,
        item: usize,
    },
    OpenDraft,
}

/// 项目弹出菜单中的一项。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SidebarMenuItemView<'a> {
    pub id: &'a str,
    pub label: &'a str,
    pub disabled: bool,
}

/// 项目行的只读数据。
pub struct SidebarProjectView<'a> {
    /// 项目复合键，用于行与菜单的稳定元素 id。
    pub key: &'a str,
    pub label: &'a str,
    pub selected: bool,
    pub unread: bool,
    pub menu_open: bool,
    pub menu_items: &'a [SidebarMenuItemView<'a>],
}

/// 服务器分组及其项目行的只读数据。
pub struct SidebarGroupView<'a> {
    pub key: &'a str,
    pub name: &'a str,
    pub collapsed: bool,
    pub sign_in_required: bool,
    pub connecting: bool,
    pub projects: &'a [SidebarProjectView<'a>],
}

/// 首页侧栏视图数据；所有文本与切片都借用自调用方模型。
pub struct SidebarView<'a> {
    /// 服务器多于一个时分组标题显示服务器名，否则显示「本机项目」。
    pub multiple_servers: bool,
    pub groups: &'a [SidebarGroupView<'a>],
    pub draft_title: Option<&'a str>,
}

/// 渲染可交互首页侧栏；`on_action` 在点击时收到动作，事件边界只持有
/// 它捕获的轻量实体或小 id。
pub fn render<F>(theme: &Theme, view: &SidebarView<'_>, on_action: F) -> Stateful<Div>
where
    F: Fn(SidebarAction, &mut Window, &mut App) + Clone + 'static,
{
    let sidebar = div()
        .id("home-projects-scroll")
        .w(theme.layout.sidebar_width)
        .h_full()
        .flex_shrink_0()
        .flex()
        .flex_col()
        .gap(px(2.))
        .p(px(8.))
        .overflow_y_scroll()
        .bg(theme.colors.sidebar_bg)
        // Windows 主区左上角为圆角，贴角的首页项目栏背景同样收圆角。
        .when(cfg!(target_os = "windows"), |el| {
            el.rounded_tl(theme.layout.radius_card)
        })
        .border_r(px(1.))
        .border_color(theme.colors.hairline)
        .child(header(theme, &on_action));

    let sidebar = view
        .groups
        .iter()
        .enumerate()
        .fold(sidebar, |sidebar, (server_index, group)| {
            let sidebar = sidebar.child(group_header(
                theme,
                view.multiple_servers,
                group,
                server_index,
                &on_action,
            ));
            if group.collapsed {
                return sidebar;
            }
            if group.projects.is_empty() {
                return sidebar.child(empty_projects(theme));
            }
            group.projects.iter().enumerate().fold(
                sidebar,
                |sidebar, (project_index, project)| {
                    sidebar.child(project_row(
                        theme,
                        project,
                        server_index,
                        project_index,
                        &on_action,
                    ))
                },
            )
        });

    sidebar.child(drafts(theme, view.draft_title, &on_action))
}

fn header<F>(theme: &Theme, on_action: &F) -> Div
where
    F: Fn(SidebarAction, &mut Window, &mut App) + Clone + 'static,
{
    div()
        .flex()
        .items_center()
        .justify_between()
        .px(px(8.))
        .py(px(6.))
        .child(
            div()
                .text_size(px(13.))
                .line_height(px(20.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.colors.text_secondary)
                .child("项目"),
        )
        .child(
            div()
                .id("home-add-project")
                .h(px(26.))
                .px(px(8.))
                .flex()
                .items_center()
                .rounded(px(8.))
                .text_size(px(12.))
                .line_height(px(18.))
                .text_color(theme.colors.text_secondary)
                .cursor_pointer()
                .hover(|style| style.bg(theme.colors.hover_bg))
                .on_click(click(on_action, SidebarAction::AddProject))
                .child("添加项目"),
        )
}

fn group_header<F>(
    theme: &Theme,
    multiple_servers: bool,
    group: &SidebarGroupView<'_>,
    server_index: usize,
    on_action: &F,
) -> Div
where
    F: Fn(SidebarAction, &mut Window, &mut App) + Clone + 'static,
{
    let arrow = if group.collapsed { "▸" } else { "▾" };
    let server_name = if multiple_servers {
        format!("{arrow} {}", group.name)
    } else {
        format!("{arrow} 本机项目")
    };
    div().flex().flex_col().gap(px(1.)).child(
        div()
            .id(format!("home-server-{}", group.key))
            .h(theme.layout.sidebar_row_height)
            .px(px(8.))
            .flex()
            .items_center()
            .gap(px(6.))
            .rounded(px(6.))
            .text_size(px(12.))
            .line_height(px(18.))
            .text_color(theme.colors.text_muted)
            .cursor_pointer()
            .hover(|style| style.bg(theme.colors.hover_bg))
            .on_click(click(on_action, SidebarAction::ToggleServer(server_index)))
            .child(server_name)
            .when(group.sign_in_required, |el| {
                el.child(
                    div()
                        .text_color(theme.colors.accent)
                        .child("需要登录"),
                )
            })
            .when(group.connecting, |el| {
                el.child(div().text_color(theme.colors.accent).child("连接中"))
            }),
    )
}

fn empty_projects(theme: &Theme) -> Div {
    div()
        .px(px(12.))
        .py(px(4.))
        .text_size(px(12.))
        .line_height(px(18.))
        .text_color(theme.colors.text_muted)
        .child("暂无项目")
}

fn project_row<F>(
    theme: &Theme,
    project: &SidebarProjectView<'_>,
    server_index: usize,
    project_index: usize,
    on_action: &F,
) -> Div
where
    F: Fn(SidebarAction, &mut Window, &mut App) + Clone + 'static,
{
    div()
        .relative()
        .flex()
        .items_center()
        .gap(px(4.))
        .child(
            div()
                .id(format!("home-project-{}", project.key))
                .flex_1()
                .min_w(px(0.))
                .h(theme.layout.sidebar_row_height)
                .px(px(8.))
                .flex()
                .items_center()
                .gap(px(6.))
                .rounded(px(6.))
                .text_size(px(13.))
                .line_height(px(20.))
                .text_color(if project.selected {
                    theme.colors.text_base
                } else {
                    theme.colors.text_main
                })
                .when(project.selected, |el| el.bg(theme.colors.active_bg))
                .when(!project.selected, |el| {
                    el.hover(|style| style.bg(theme.colors.hover_bg))
                })
                .cursor_pointer()
                .on_click(click(
                    on_action,
                    SidebarAction::SelectProject {
                        server: server_index,
                        project: project_index,
                    },
                ))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(SharedString::from(project.label)),
                )
                .when(project.unread, |el| {
                    el.child(
                        div()
                            .size(px(6.))
                            .rounded(px(999.))
                            .bg(theme.colors.accent),
                    )
                }),
        )
        .child(
            div()
                .id(format!("home-project-menu-trigger-{}", project.key))
                .size(px(24.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(6.))
                .text_size(px(13.))
                .text_color(theme.colors.text_muted)
                .cursor_pointer()
                .hover(|style| style.bg(theme.colors.hover_bg))
                .on_click(click(
                    on_action,
                    SidebarAction::ToggleProjectMenu {
                        server: server_index,
                        project: project_index,
                    },
                ))
                .child("⋯"),
        )
        .when(project.menu_open, |el| {
            let menu_rows: Vec<AnyElement> = project
                .menu_items
                .iter()
                .enumerate()
                .map(|(item_index, item)| {
                    let action = SidebarAction::ProjectMenuItem {
                        server: server_index,
                        project: project_index,
                        item: item_index,
                    };
                    let row = list_row(
                        theme,
                        format!("home-project-menu-item-{}", item.id),
                        SharedString::from(item.label),
                        false,
                        item.disabled,
                        click(on_action, action),
                    );
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .child(
                            div()
                                .w_full()
                                .h(px(1.))
                                .bg(theme.colors.menu_separator),
                        )
                        .child(row)
                        .into_any_element()
                })
                .collect();
            el.child(
                div()
                    .id("home-project-menu")
                    .absolute()
                    .top(px(28.))
                    .left(px(0.))
                    .child(
                        popover(theme)
                            .w(px(200.))
                            .p(px(4.))
                            .children(menu_rows),
                    ),
            )
        })
}

fn drafts<F>(theme: &Theme, draft_title: Option<&str>, on_action: &F) -> Div
where
    F: Fn(SidebarAction, &mut Window, &mut App) + Clone + 'static,
{
    let label = SharedString::from(draft_title.unwrap_or("新会话"));
    div()
        .mt(px(8.))
        .pt(px(8.))
        .border_t(px(1.))
        .border_color(theme.colors.hairline)
        .flex()
        .flex_col()
        .gap(px(2.))
        .child(
            div()
                .px(px(8.))
                .py(px(4.))
                .text_size(px(12.))
                .line_height(px(18.))
                .text_color(theme.colors.text_muted)
                .child("未提交草稿"),
        )
        .child(
            div()
                .id("home-local-draft")
                .h(theme.layout.sidebar_row_height)
                .px(px(8.))
                .flex()
                .items_center()
                .rounded(px(6.))
                .text_size(px(13.))
                .line_height(px(20.))
                .text_color(theme.colors.text_main)
                .cursor_pointer()
                .hover(|style| style.bg(theme.colors.hover_bg))
                .on_click(click(on_action, SidebarAction::OpenDraft))
                .child(
                    div()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(label),
                ),
        )
}

fn click<F>(
    on_action: &F,
    action: SidebarAction,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static
where
    F: Fn(SidebarAction, &mut Window, &mut App) + Clone + 'static,
{
    let handler = on_action.clone();
    move |_, window, cx| handler(action, window, cx)
}
