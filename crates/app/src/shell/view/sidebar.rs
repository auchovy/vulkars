// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 左侧导航栏的基础框架视觉组件，对应 Electron
//! `packages/app/src/shell/replica/sidebar.tsx` 与 `primary-nav.tsx`。
//!
//! 组件只接收借用式行数据与 [`SidebarAction`]，不感知路由与导航状态；
//! 数据投影和动作到路由的映射由 app 层负责。

use gpui::{
    AnyElement, App, Div, FontWeight, Pixels, ScrollHandle, SharedString, Stateful, Window, div,
    prelude::*, px,
};

use theme::{Theme, ui_rem};
use ui::icons::{self, Icon};
use ui::widgets::{BadgeVariant, ButtonVariant, badge, button, checkbox};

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
    Search,
    Archive,
    Locate,
    ToggleProject(usize),
    OpenSession { project: usize, session: usize },
    Settings,
    ManagerClose,
    ManagerRefresh,
    ManagerToggle(usize),
    ManagerArchive,
    ManagerUnarchive,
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

/// 会话管理面板里的单行只读数据。
pub struct SidebarManagerEntry<'a> {
    pub title: &'a str,
    pub archived: bool,
    pub selected: bool,
}

/// 会话管理面板的视图数据；`Some` 时滚动区显示会话管理列表。
pub struct SidebarManagerView<'a> {
    pub entries: &'a [SidebarManagerEntry<'a>],
    pub loading: bool,
    pub error: Option<&'a str>,
}

/// 侧栏视图数据；`projects` 直接借用调用方模型，不复制行。
pub struct SidebarView<'a, P> {
    /// 侧栏宽度，由调用方按布局状态给出。
    pub width: Pixels,
    pub active_rail: Option<RailDestination>,
    pub active_project: Option<usize>,
    pub selected_session: Option<(usize, usize)>,
    pub projects: &'a [P],
    /// 侧栏滚动区句柄，用于定位按钮滚动到当前会话行。
    pub scroll: &'a ScrollHandle,
    /// 搜索关键词；非空时只保留标题或项目名匹配的行。
    pub query: &'a str,
    /// 会话管理面板数据；`Some` 时滚动区改为会话管理列表。
    pub manager: Option<SidebarManagerView<'a>>,
    pub account_name: Option<&'a str>,
    pub reconnecting: bool,
}

/// 渲染可交互侧栏；`on_action` 在点击时收到动作，事件边界只持有
/// 它捕获的轻量实体或小 id。`search_input` 为 `Some` 时在工作区行下方
/// 展开搜索框，内容由调用方用通用输入控件构造。
pub fn render<P, F>(
    theme: &Theme,
    view: &SidebarView<'_, P>,
    search_input: Option<AnyElement>,
    on_action: F,
) -> AnyElement
where
    P: SidebarProjectData,
    F: Fn(SidebarAction, &mut Window, &mut App) + Clone + 'static,
{
    let search_open = search_input.is_some();
    let manager_open = view.manager.is_some();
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
        .child(workspace_actions(
            theme,
            view.selected_session.is_some() && !manager_open,
            search_open,
            manager_open,
            &on_action,
        ))
        .when_some(search_input, |el, input| {
            el.child(div().flex_shrink_0().px(px(8.)).pb(px(4.)).child(input))
        })
        .when_some(view.manager.as_ref(), |el, manager| {
            el.child(manager_controls(theme, manager, &on_action))
        })
        .child(scroll_area(theme, view, &on_action))
        .child(footer(theme, view, &on_action))
        .into_any_element()
}

/// 渲染无交互的静态侧栏，供未接线路由的占位调用。
pub fn render_static<P: SidebarProjectData>(
    theme: &Theme,
    view: &SidebarView<'_, P>,
) -> AnyElement {
    render(theme, view, None, |_, _, _| {})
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
                .text_size(ui_rem(12.))
                .line_height(ui_rem(18.))
                .text_color(theme.colors.sidebar_text_tertiary)
                .shadow(vec![crate::module::inset_hairline(theme.colors.hairline)])
                .child("预览版 v3.6.3"),
        )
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
        .text_size(ui_rem(13.))
        .line_height(ui_rem(20.))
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
                .text_size(ui_rem(13.))
                .line_height(ui_rem(20.))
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
                        .shadow(vec![crate::module::inset_hairline(theme.colors.hairline)])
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

fn workspace_actions<F>(
    theme: &Theme,
    locatable: bool,
    search_open: bool,
    manager_open: bool,
    on_action: &F,
) -> Div
where
    F: Fn(SidebarAction, &mut Window, &mut App) + Clone + 'static,
{
    div()
        .mt(px(8.))
        .h(px(28.))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_end()
        .gap(px(2.))
        .pl(px(8.))
        .pr(px(12.))
        .child(head_button(
            theme,
            "sidebar-workspace-search",
            Icon::NewMagnifyingGlass,
            SidebarAction::Search,
            true,
            search_open,
            on_action,
        ))
        .child(head_button(
            theme,
            "sidebar-workspace-archive",
            Icon::ArchiveBox,
            SidebarAction::Archive,
            true,
            manager_open,
            on_action,
        ))
        .child(head_button(
            theme,
            "sidebar-workspace-locate",
            Icon::Locate,
            SidebarAction::Locate,
            locatable,
            false,
            on_action,
        ))
}

fn head_button<F>(
    theme: &Theme,
    id: &'static str,
    icon: Icon,
    action: SidebarAction,
    enabled: bool,
    pressed: bool,
    on_action: &F,
) -> Stateful<Div>
where
    F: Fn(SidebarAction, &mut Window, &mut App) + Clone + 'static,
{
    let colors = theme.colors;
    let icon_color = if pressed {
        colors.text_row
    } else {
        colors.sidebar_icon
    };
    let button = div()
        .id(id)
        .size(px(24.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(theme.layout.radius_row)
        .group(id)
        .when(pressed, |el| el.bg(colors.active_bg))
        .child(
            icon.view(16., icon_color)
                .group_hover(id, move |style| style.text_color(colors.text_row)),
        );
    if !enabled {
        return button.opacity(0.4);
    }
    let on_action = on_action.clone();
    button
        .cursor_pointer()
        .when(!pressed, |el| {
            el.hover(move |style| style.bg(colors.hover_strong))
        })
        .on_click(move |_, window, cx| on_action(action, window, cx))
}

fn scroll_area<P, F>(theme: &Theme, view: &SidebarView<'_, P>, on_action: &F) -> Stateful<Div>
where
    P: SidebarProjectData,
    F: Fn(SidebarAction, &mut Window, &mut App) + Clone + 'static,
{
    let scroll = div()
        .id("sidebar-scroll")
        .flex_1()
        .min_h(px(0.))
        .w_full()
        .overflow_y_scroll()
        .track_scroll(view.scroll)
        .px(px(8.))
        .pb(px(12.))
        .flex()
        .flex_col()
        .gap(px(2.));
    if let Some(manager) = view.manager.as_ref() {
        return scroll.child(manager_list(theme, manager, on_action));
    }
    let query = view.query.trim().to_lowercase();
    let filtering = !query.is_empty();
    let mut rows: Vec<AnyElement> = Vec::new();
    if view.projects.is_empty() {
        rows.push(empty_hint(theme, "还没有会话").into_any_element());
    } else {
        rows.push(section_header(theme, "工作区").into_any_element());
        let mut session_base = 0usize;
        for (index, project) in view.projects.iter().enumerate() {
            let project_matches = filtering && project.name().to_lowercase().contains(&query);
            let visible: Vec<usize> = project
                .sessions()
                .iter()
                .enumerate()
                .filter(|(_, session)| {
                    !filtering || project_matches || session.title().to_lowercase().contains(&query)
                })
                .map(|(offset, _)| offset)
                .collect();
            if filtering && !project_matches && visible.is_empty() {
                session_base += project.sessions().len();
                continue;
            }
            let expanded = if filtering && !visible.is_empty() {
                true
            } else {
                project.expanded()
            };
            let row = project_row(
                theme,
                project,
                expanded,
                view.active_project == Some(index),
                index,
            );
            rows.push(
                attach(row, SidebarAction::ToggleProject(index), on_action).into_any_element(),
            );
            if expanded {
                for offset in visible {
                    let session = &project.sessions()[offset];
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
                    rows.push(attach(row, action, on_action).into_any_element());
                }
            }
            session_base += project.sessions().len();
        }
        if filtering && rows.len() == 1 {
            rows.push(empty_hint(theme, "没有匹配的会话").into_any_element());
        }
    }
    scroll.children(rows)
}

fn empty_hint(theme: &Theme, label: &str) -> Div {
    div()
        .px(px(4.))
        .py(px(8.))
        .text_size(ui_rem(13.))
        .line_height(ui_rem(20.))
        .text_color(theme.colors.sidebar_text_tertiary)
        .child(label.to_owned())
}

/// 会话管理面板的标题、刷新与关闭按钮，以及批量归档/恢复操作行。
fn manager_controls<F>(theme: &Theme, manager: &SidebarManagerView<'_>, on_action: &F) -> Div
where
    F: Fn(SidebarAction, &mut Window, &mut App) + Clone + 'static,
{
    let title = format!("会话管理 {}", manager.entries.len());
    let head = div()
        .flex()
        .items_center()
        .justify_between()
        .px(px(8.))
        .h(px(28.))
        .child(
            div()
                .min_w(px(0.))
                .flex_1()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_size(ui_rem(13.))
                .line_height(ui_rem(20.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.colors.sidebar_text)
                .child(title),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(2.))
                .child(small_icon_button(
                    theme,
                    "sidebar-manager-refresh",
                    Icon::Refresh,
                    SidebarAction::ManagerRefresh,
                    on_action,
                ))
                .child(small_icon_button(
                    theme,
                    "sidebar-manager-close",
                    Icon::XmarkSmall,
                    SidebarAction::ManagerClose,
                    on_action,
                )),
        );
    let active = manager
        .entries
        .iter()
        .filter(|entry| entry.selected && !entry.archived)
        .count();
    let archived = manager
        .entries
        .iter()
        .filter(|entry| entry.selected && entry.archived)
        .count();
    let actions = div()
        .flex()
        .items_center()
        .gap(px(6.))
        .px(px(8.))
        .pb(px(6.))
        .child(
            div()
                .min_w(px(0.))
                .flex_1()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_size(ui_rem(12.))
                .line_height(ui_rem(18.))
                .text_color(theme.colors.sidebar_text_tertiary)
                .child(format!("已选 {} 项", active + archived)),
        )
        .child(manager_button(
            theme,
            "sidebar-manager-archive",
            "归档",
            manager.loading || active == 0,
            SidebarAction::ManagerArchive,
            on_action,
        ))
        .child(manager_button(
            theme,
            "sidebar-manager-unarchive",
            "恢复",
            manager.loading || archived == 0,
            SidebarAction::ManagerUnarchive,
            on_action,
        ));
    div().flex_shrink_0().pb(px(4.)).child(head).child(actions)
}

fn small_icon_button<F>(
    theme: &Theme,
    id: &'static str,
    icon: Icon,
    action: SidebarAction,
    on_action: &F,
) -> Stateful<Div>
where
    F: Fn(SidebarAction, &mut Window, &mut App) + Clone + 'static,
{
    let colors = theme.colors;
    let on_action = on_action.clone();
    div()
        .id(id)
        .size(px(24.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(theme.layout.radius_row)
        .group(id)
        .cursor_pointer()
        .hover(move |style| style.bg(colors.hover_strong))
        .child(
            icon.view(16., colors.sidebar_icon)
                .group_hover(id, move |style| style.text_color(colors.text_row)),
        )
        .on_click(move |_, window, cx| on_action(action, window, cx))
}

fn manager_button<F>(
    theme: &Theme,
    id: &'static str,
    label: &'static str,
    disabled: bool,
    action: SidebarAction,
    on_action: &F,
) -> Stateful<Div>
where
    F: Fn(SidebarAction, &mut Window, &mut App) + Clone + 'static,
{
    let on_action = on_action.clone();
    button(
        theme,
        id,
        label,
        ButtonVariant::Secondary,
        disabled,
        move |_, window, cx| on_action(action, window, cx),
    )
    .h(px(28.))
    .px(px(10.))
    .text_size(ui_rem(12.))
    .line_height(ui_rem(18.))
    .rounded(theme.layout.radius_row)
}

fn manager_list<F>(theme: &Theme, manager: &SidebarManagerView<'_>, on_action: &F) -> AnyElement
where
    F: Fn(SidebarAction, &mut Window, &mut App) + Clone + 'static,
{
    if let Some(error) = manager.error {
        return empty_hint(theme, error)
            .text_color(theme.colors.danger)
            .into_any_element();
    }
    if manager.loading && manager.entries.is_empty() {
        return empty_hint(theme, "正在加载会话…").into_any_element();
    }
    if manager.entries.is_empty() {
        return empty_hint(theme, "还没有会话").into_any_element();
    }
    let rows = manager.entries.iter().enumerate().map(|(index, entry)| {
        let handler = on_action.clone();
        let checkbox = checkbox(
            theme,
            ("sidebar-manager-row", index),
            entry.title.to_owned(),
            entry.selected,
            false,
            move |_, window, cx| handler(SidebarAction::ManagerToggle(index), window, cx),
        );
        let row = div()
            .id(("sidebar-manager-line", index))
            .flex()
            .items_center()
            .gap(px(6.))
            .h(theme.layout.sidebar_row_height)
            .px(px(8.))
            .rounded(theme.layout.radius_row)
            .hover(|style| style.bg(theme.colors.hover_strong))
            .child(
                div()
                    .min_w(px(0.))
                    .flex_1()
                    .overflow_hidden()
                    .child(checkbox.flex_1().min_w(px(0.))),
            );
        if entry.archived {
            row.child(badge(theme, "已归档", BadgeVariant::Subtle).flex_shrink_0())
        } else {
            row
        }
    });
    div()
        .flex()
        .flex_col()
        .gap(px(2.))
        .children(rows)
        .into_any_element()
}

fn section_header(theme: &Theme, label: &'static str) -> Div {
    div()
        .mb(px(4.))
        .px(px(8.))
        .h(px(20.))
        .flex()
        .items_center()
        .text_size(ui_rem(13.))
        .line_height(ui_rem(20.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme.colors.sidebar_text)
        .child(label)
}

fn project_row<P: SidebarProjectData>(
    theme: &Theme,
    project: &P,
    expanded: bool,
    active: bool,
    index: usize,
) -> Stateful<Div> {
    let icon = if expanded {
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
        .text_size(ui_rem(14.))
        .line_height(ui_rem(20.))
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
        .pl(px(8.) + theme.layout.sidebar_child_indent)
        .pr(px(8.))
        .text_size(ui_rem(14.))
        .line_height(ui_rem(20.))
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
                .shadow(vec![crate::module::inset_hairline(theme.colors.hairline)])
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
                .text_size(ui_rem(13.))
                .line_height(ui_rem(16.))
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
    element.on_click(move |_, window, cx| {
        handler(action, window, cx);
    })
}
