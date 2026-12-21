// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 左侧导航栏的基础框架视觉组件，对应 Electron
//! `packages/app/src/shell/replica/sidebar.tsx` 与 `primary-nav.tsx`。
//!
//! 组件只接收借用式行数据与 [`SidebarAction`]，不感知路由与导航状态；
//! 数据投影和动作到路由的映射由 app 层负责。

use gpui::{
    AnyElement, App, BoxShadow, Div, FontWeight, Pixels, SharedString, Stateful, Window, div,
    prelude::*, px,
};

use crate::icons::{self, Icon};
use crate::theme::Theme;

/// 侧栏一级导航的目的地，顺序与 Electron `primary-nav.tsx` 的
/// `DESTINATIONS` 一致。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RailDestination {
    Inbox,
    Scheduled,
    Knowledge,
    Explore,
}

impl RailDestination {
    pub const ALL: [Self; 4] = [Self::Inbox, Self::Scheduled, Self::Knowledge, Self::Explore];

    /// 行元素的稳定 id，同窗口内唯一即可。
    fn element_id(self) -> &'static str {
        match self {
            Self::Inbox => "sidebar-nav-inbox",
            Self::Scheduled => "sidebar-nav-scheduled",
            Self::Knowledge => "sidebar-nav-knowledge",
            Self::Explore => "sidebar-nav-explore",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Inbox => "收件箱",
            Self::Scheduled => "定时任务",
            Self::Knowledge => "知识库",
            Self::Explore => "探索",
        }
    }

    pub fn icon(self) -> Icon {
        match self {
            Self::Inbox => Icon::RailInbox,
            Self::Scheduled => Icon::RailHistory,
            Self::Knowledge => Icon::RailLibrary,
            Self::Explore => Icon::RailCompass,
        }
    }
}

/// 侧栏点击动作；索引指向传入 [`SidebarView`] 的 `projects` 切片。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidebarAction {
    NewSession,
    Navigate(RailDestination),
    ToggleProject(usize),
    OpenSession { project: usize, session: usize },
    Settings,
}

/// 会话行的只读数据。
pub trait SidebarSessionData {
    fn title(&self) -> &str;
    fn unread(&self) -> bool;
}

/// 项目分组的只读数据。
pub trait SidebarProjectData {
    type Session: SidebarSessionData;

    fn name(&self) -> &str;
    fn expanded(&self) -> bool;
    fn sessions(&self) -> &[Self::Session];
}

/// 侧栏视图数据；`projects` 直接借用调用方模型，不复制行。
pub struct SidebarView<'a, P> {
    /// 侧栏宽度，由调用方按布局状态给出。
    pub width: Pixels,
    pub active_rail: Option<RailDestination>,
    pub active_project: Option<usize>,
    pub selected_session: Option<(usize, usize)>,
    pub projects: &'a [P],
    pub account_name: Option<&'a str>,
    pub reconnecting: bool,
}

/// 渲染可交互侧栏；`on_action` 在点击时收到动作，事件边界只持有
/// 它捕获的轻量实体或小 id。
pub fn render<P, F>(theme: &Theme, view: &SidebarView<'_, P>, on_action: F) -> AnyElement
where
    P: SidebarProjectData,
    F: Fn(SidebarAction, &mut Window, &mut App) + Clone + 'static,
{
    div()
        .relative()
        .w(view.width)
        .h_full()
        .flex_shrink_0()
        .flex()
        .flex_col()
        .bg(theme.colors.sidebar_bg)
        .pt(px(8.))
        .child(brand(theme))
        .child(new_session_button(theme, &on_action))
        .child(primary_nav(theme, view.active_rail, &on_action))
        .child(workspace_head(theme))
        .child(scroll_area(theme, view, &on_action))
        .child(footer(theme, view, &on_action))
        // Electron 只在 macOS 的侧栏右缘画发丝分割线，Windows 保持无分割的表面。
        .when(cfg!(target_os = "macos"), |el| {
            el.child(sidebar_edge(theme))
        })
        .into_any_element()
}

/// 渲染无交互的静态侧栏，供未接线路由的占位调用。
pub fn render_static<P: SidebarProjectData>(
    theme: &Theme,
    view: &SidebarView<'_, P>,
) -> AnyElement {
    render(theme, view, |_, _, _| {})
}

fn sidebar_edge(theme: &Theme) -> Div {
    div()
        .absolute()
        .top(px(0.))
        .right(px(0.))
        .bottom(px(0.))
        .w(px(0.5))
        .bg(theme.colors.hairline)
}

fn brand(theme: &Theme) -> Div {
    div()
        .mb(px(12.))
        .flex()
        .items_center()
        .gap(px(8.))
        .h(px(32.))
        .flex_shrink_0()
        .px(px(16.))
        .child(icons::brand_wordmark(20., theme.colors.brand_logo))
        .child(
            div()
                .flex_shrink_0()
                .px(px(6.))
                .rounded_full()
                .text_size(px(12.))
                .line_height(px(18.))
                .text_color(theme.colors.sidebar_text_tertiary)
                .shadow(vec![inset_hairline(theme)])
                .child("预览版 v3.6.3"),
        )
}

fn inset_hairline(theme: &Theme) -> BoxShadow {
    BoxShadow::new(px(0.), px(0.), theme.colors.hairline.into())
        .spread_radius(px(0.5))
        .inset()
}

fn new_session_button<F>(theme: &Theme, on_action: &F) -> Stateful<Div>
where
    F: Fn(SidebarAction, &mut Window, &mut App) + Clone + 'static,
{
    let row = div()
        .id("sidebar-new-session")
        .mx(px(8.))
        .mb(px(12.))
        .h(theme.layout.sidebar_new_chat_height)
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .gap(px(6.))
        .rounded(theme.layout.radius_card)
        .px(px(8.))
        .bg(theme.colors.inverse_bg)
        .text_size(px(13.))
        .line_height(px(20.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme.colors.inverse_fg)
        .hover(|style| style.bg(theme.colors.inverse_hover_bg))
        .child(Icon::NewPlus.view(16., theme.colors.inverse_fg))
        .child("新会话");
    attach(row, SidebarAction::NewSession, on_action)
}

fn primary_nav<F>(theme: &Theme, active: Option<RailDestination>, on_action: &F) -> Div
where
    F: Fn(SidebarAction, &mut Window, &mut App) + Clone + 'static,
{
    RailDestination::ALL.into_iter().fold(
        div()
            .flex()
            .flex_shrink_0()
            .flex_col()
            .gap(px(2.))
            .px(px(8.))
            .pb(px(8.)),
        |nav, destination| {
            let selected = active == Some(destination);
            let text_color = if selected {
                theme.colors.text_row
            } else {
                theme.colors.sidebar_text
            };
            let icon_color = if selected {
                theme.colors.text_row
            } else {
                theme.colors.sidebar_icon
            };
            let row = div()
                .id(destination.element_id())
                .relative()
                .h(theme.layout.sidebar_primary_row_height)
                .w_full()
                .flex()
                .items_center()
                .gap(px(6.))
                .rounded(theme.layout.radius_row)
                .px(px(8.))
                .text_size(px(13.))
                .line_height(px(20.))
                .text_color(text_color)
                .hover(|style| {
                    style
                        .bg(theme.colors.hover_strong)
                        .text_color(theme.colors.text_row)
                })
                .child(destination.icon().view(16., icon_color))
                .child(
                    div()
                        .min_w(px(0.))
                        .flex_1()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(destination.label()),
                )
                .when(selected, |el| {
                    el.bg(theme.colors.raised_bg)
                        .shadow(vec![inset_hairline(theme)])
                        .child(selected_bar(theme))
                });
            nav.child(attach(row, SidebarAction::Navigate(destination), on_action))
        },
    )
}

/// 选中行左缘的 2px 指示条，与选中底色和描边一起表达选中态。
fn selected_bar(theme: &Theme) -> Div {
    div()
        .absolute()
        .left(px(0.))
        .top(px(8.))
        .bottom(px(8.))
        .w(px(2.))
        .rounded_full()
        .bg(theme.colors.text_row)
}

fn workspace_head(theme: &Theme) -> Div {
    div()
        .mt(px(8.))
        .h(px(28.))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_end()
        .pl(px(8.))
        .pr(px(12.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(2.))
                .child(head_button(
                    theme,
                    "sidebar-head-search",
                    Icon::NewMagnifyingGlass,
                    16.,
                ))
                .child(head_button(
                    theme,
                    "sidebar-head-archive",
                    Icon::ArchiveBox,
                    14.,
                ))
                .child(head_button(theme, "sidebar-head-locate", Icon::Locate, 14.)),
        )
}

fn head_button(theme: &Theme, id: &'static str, icon: Icon, size: f32) -> Stateful<Div> {
    div()
        .id(id)
        .size(px(24.))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(8.))
        .cursor_pointer()
        .hover(|style| style.bg(theme.colors.hover_strong))
        .child(icon.view(size, theme.colors.sidebar_icon))
}

fn scroll_area<P, F>(theme: &Theme, view: &SidebarView<'_, P>, on_action: &F) -> AnyElement
where
    P: SidebarProjectData,
    F: Fn(SidebarAction, &mut Window, &mut App) + Clone + 'static,
{
    let content = if view.projects.is_empty() {
        div()
            .px(px(4.))
            .py(px(8.))
            .text_size(px(13.))
            .line_height(px(20.))
            .text_color(theme.colors.sidebar_text_tertiary)
            .child("还没有会话")
    } else {
        let mut base = 0usize;
        let blocks = view.projects.iter().enumerate().map(|(index, project)| {
            let block = project_block(theme, view, project, index, base, on_action);
            base += project.sessions().len();
            block
        });
        div()
            .flex()
            .flex_col()
            .gap(px(2.))
            .child(section_header(theme, "工作区"))
            .child(div().flex().flex_col().gap(px(2.)).children(blocks))
    };

    div()
        .id("sidebar-scroll")
        .flex_1()
        .min_h(px(0.))
        .w_full()
        .overflow_y_scroll()
        .px(px(8.))
        .pb(px(12.))
        .flex()
        .flex_col()
        .gap(px(12.))
        .child(content)
        .into_any_element()
}

fn project_block<P, F>(
    theme: &Theme,
    view: &SidebarView<'_, P>,
    project: &P,
    index: usize,
    session_base: usize,
    on_action: &F,
) -> Div
where
    P: SidebarProjectData,
    F: Fn(SidebarAction, &mut Window, &mut App) + Clone + 'static,
{
    let active = view.active_project == Some(index);
    let row = project_row(theme, project, active, index);
    let row = attach(row, SidebarAction::ToggleProject(index), on_action);
    let block = div().flex().flex_col().gap(px(2.)).child(row);
    if !project.expanded() || project.sessions().is_empty() {
        return block;
    }
    let sessions = project
        .sessions()
        .iter()
        .enumerate()
        .map(|(offset, session)| {
            let row = session_row(
                theme,
                session.title(),
                session.unread(),
                view.selected_session == Some((index, offset)),
                session_base + offset,
            );
            let action = SidebarAction::OpenSession {
                project: index,
                session: offset,
            };
            attach(row, action, on_action)
        });
    block.child(
        div()
            .flex()
            .flex_col()
            .gap(px(2.))
            .pl(theme.layout.sidebar_child_indent)
            .children(sessions),
    )
}

fn section_header(theme: &Theme, label: &'static str) -> Div {
    div()
        .mb(px(4.))
        .px(px(8.))
        .h(px(20.))
        .flex()
        .items_center()
        .text_size(px(13.))
        .line_height(px(20.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme.colors.sidebar_text)
        .child(label)
}

fn project_row<P: SidebarProjectData>(
    theme: &Theme,
    project: &P,
    active: bool,
    index: usize,
) -> Stateful<Div> {
    let icon = if project.expanded() {
        Icon::FolderOpen
    } else {
        Icon::Folder
    };
    let (icon_color, name_color) = if active {
        (theme.colors.icon_accent, theme.colors.text_row)
    } else {
        (theme.colors.sidebar_icon, theme.colors.sidebar_text)
    };
    div()
        .id(("sidebar-project", index))
        .h(theme.layout.sidebar_row_height)
        .w_full()
        .flex()
        .items_center()
        .gap(px(8.))
        .rounded(theme.layout.radius_row)
        .px(px(8.))
        .text_size(px(14.))
        .line_height(px(20.))
        .hover(|style| style.bg(theme.colors.hover_strong))
        .child(icon.view(16., icon_color))
        .child(
            div()
                .min_w(px(0.))
                .flex_1()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_color(name_color)
                .child(SharedString::from(project.name())),
        )
        .child(Icon::NewChevronDown.view(16., theme.colors.sidebar_icon))
}

fn session_row(
    theme: &Theme,
    title: &str,
    unread: bool,
    selected: bool,
    index: usize,
) -> Stateful<Div> {
    div()
        .id(("sidebar-session", index))
        .relative()
        .h(theme.layout.sidebar_row_height)
        .w_full()
        .flex()
        .items_center()
        .gap(px(8.))
        .rounded(theme.layout.radius_row)
        .px(px(8.))
        .text_size(px(14.))
        .line_height(px(20.))
        .text_color(theme.colors.text_row)
        .hover(|style| style.bg(theme.colors.hover_strong))
        .child(Icon::Bubble5.view(16., theme.colors.sidebar_icon))
        .child(
            div()
                .min_w(px(0.))
                .flex_1()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(SharedString::from(title)),
        )
        .when(unread, |el| {
            el.child(
                div()
                    .size(px(6.))
                    .flex_shrink_0()
                    .rounded_full()
                    .bg(theme.colors.accent),
            )
        })
        .when(selected, |el| {
            el.bg(theme.colors.raised_bg)
                .shadow(vec![inset_hairline(theme)])
                .child(selected_bar(theme))
        })
}

fn footer<P, F>(theme: &Theme, view: &SidebarView<'_, P>, on_action: &F) -> Div
where
    P: SidebarProjectData,
    F: Fn(SidebarAction, &mut Window, &mut App) + Clone + 'static,
{
    let online = !view.reconnecting;
    let name = if view.reconnecting {
        "正在连接…"
    } else {
        view.account_name.unwrap_or("本地账户")
    };
    let row = div()
        .id("sidebar-settings")
        .h(theme.layout.sidebar_footer_height)
        .w_full()
        .flex()
        .items_center()
        .gap(px(8.))
        .rounded(theme.layout.radius_row)
        .px(px(6.))
        .hover(|style| style.bg(theme.colors.hover_strong))
        .child(icons::brand_mark(
            24.,
            theme.colors.brand_logo,
            theme.colors.brand_on,
        ))
        .child(
            div()
                .min_w(px(0.))
                .flex_1()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_size(px(13.))
                .line_height(px(16.))
                .text_color(theme.colors.text_row)
                .child(SharedString::from(name)),
        )
        .child(
            div()
                .size(px(6.))
                .flex_shrink_0()
                .rounded_full()
                .bg(if online {
                    theme.colors.success
                } else {
                    theme.colors.warning
                }),
        );
    div().flex_shrink_0().px(px(8.)).pb(px(8.)).child(attach(
        row,
        SidebarAction::Settings,
        on_action,
    ))
}

fn attach<F>(element: Stateful<Div>, action: SidebarAction, on_action: &F) -> Stateful<Div>
where
    F: Fn(SidebarAction, &mut Window, &mut App) + Clone + 'static,
{
    let handler = on_action.clone();
    element.cursor_pointer().on_click(move |_, window, cx| {
        handler(action, window, cx);
    })
}
