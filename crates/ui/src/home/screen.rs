// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 首页主内容：顶部搜索栏、会话分组列表、行内菜单与项目对话框。

use gpui::{AnyElement, App, ClickEvent, Div, FontWeight, Stateful, Window, div, prelude::*, px};

use crate::theme::Theme;
use crate::widgets;

/// 搜索结果行。
pub struct SearchRowView<'a> {
    pub key: &'a str,
    pub session_id: &'a str,
    pub label: &'a str,
    pub active: bool,
}

/// 会话列表行。
pub struct SessionRowView<'a> {
    pub id: &'a str,
    pub title: &'a str,
    pub project_name: &'a str,
    pub subtitle: &'a str,
    pub pinned: bool,
    pub show_project_name: bool,
    pub open_tab: bool,
    pub menu_open: bool,
    pub rename_draft: Option<&'a str>,
}

/// 按时间分组的会话。
pub struct SessionGroupView<'a> {
    pub title: &'a str,
    pub count: usize,
    pub sessions: &'a [SessionRowView<'a>],
}

/// 右侧会话区的内容状态。
pub enum HomeBody<'a> {
    Loading,
    Error { message: &'a str },
    Empty,
    Ready { groups: &'a [SessionGroupView<'a>] },
    Search { query: &'a str, rows: &'a [SearchRowView<'a>] },
}

/// 项目重命名浮层视图。
pub struct RenameDialogView<'a> {
    pub label: &'a str,
}

/// 项目删除确认对话框视图。
pub struct DeleteDialogView<'a> {
    pub title: &'a str,
    pub description: &'a str,
    pub cancel_label: &'a str,
    pub confirm_label: &'a str,
}

/// 首页屏幕视图。
pub struct HomeView<'a> {
    pub search_placeholder: &'a str,
    pub search_value: &'a str,
    pub search_open: bool,
    pub search_hint: &'a str,
    pub body: HomeBody<'a>,
    pub rename: Option<RenameDialogView<'a>>,
    pub delete: Option<DeleteDialogView<'a>>,
}

/// 首页交互动作。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HomeAction {
    SearchFocus,
    NewSession,
    Retry,
    OpenSession(String),
    ToggleSessionMenu(String),
    TogglePin(String),
    ArchiveSession(String),
    BeginRename(String),
    CommitRename,
    CancelRename,
    CancelDelete,
    ConfirmDelete,
}

/// 渲染首页；`sidebar` 由调用方传入已渲染的项目侧栏。
pub fn render<F>(
    theme: &Theme,
    view: &HomeView<'_>,
    sidebar: impl IntoElement,
    on_action: F,
) -> Div
where
    F: Fn(HomeAction, &mut Window, &mut App) + Clone + 'static,
{
    let mut header = div()
        .h(px(52.))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.))
        .px(px(20.))
        .border_b(px(1.))
        .border_color(theme.colors.hairline)
        .child(
            div().id("home-search").flex_1().max_w(px(320.)).child(
                widgets::search_input(theme, view.search_value, view.search_placeholder)
                    .id("home-search-input")
                    .cursor_pointer()
                    .on_click(click(&on_action, HomeAction::SearchFocus)),
            ),
        )
        .child(
            div()
                .id("home-new-session")
                .h(px(30.))
                .px(px(14.))
                .flex()
                .items_center()
                .rounded(px(999.))
                .bg(theme.colors.send_bg)
                .text_size(px(13.))
                .line_height(px(20.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.colors.text_base)
                .cursor_pointer()
                .hover(|style| style.bg(theme.colors.active_bg))
                .on_click(click(&on_action, HomeAction::NewSession))
                .child("新会话"),
        );

    if view.search_open {
        header = header.child(
            div()
                .text_size(px(12.))
                .line_height(px(18.))
                .text_color(theme.colors.text_muted)
                .child(view.search_hint.to_owned()),
        );
    }

    let mut right = div()
        .flex_1()
        .min_w(px(0.))
        .h_full()
        .flex()
        .flex_col()
        .bg(theme.colors.main_bg)
        .child(header)
        .child(session_list(theme, &view.body, &on_action));

    if let Some(rename) = &view.rename {
        right = right.child(
            div().absolute().bottom(px(16.)).right(px(16.)).child(
                widgets::popover(theme)
                    .w(px(280.))
                    .child(
                        div()
                            .text_size(px(13.))
                            .line_height(px(20.))
                            .font_weight(FontWeight::MEDIUM)
                            .child("重命名项目"),
                    )
                    .child(
                        div()
                            .h(px(30.))
                            .px(px(8.))
                            .flex()
                            .items_center()
                            .rounded(px(8.))
                            .bg(theme.colors.main_bg)
                            .border(px(1.))
                            .border_color(theme.colors.hairline)
                            .text_size(px(13.))
                            .child(rename.label.to_owned()),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_end()
                            .gap(px(6.))
                            .child(
                                div()
                                    .id("home-project-rename-cancel")
                                    .h(px(26.))
                                    .px(px(10.))
                                    .flex()
                                    .items_center()
                                    .rounded(px(8.))
                                    .text_size(px(12.))
                                    .line_height(px(18.))
                                    .cursor_pointer()
                                    .hover(|style| style.bg(theme.colors.hover_bg))
                                    .on_click(click(&on_action, HomeAction::CancelRename))
                                    .child("取消"),
                            )
                            .child(
                                div()
                                    .id("home-project-rename-save")
                                    .h(px(26.))
                                    .px(px(10.))
                                    .flex()
                                    .items_center()
                                    .rounded(px(8.))
                                    .bg(theme.colors.send_bg)
                                    .text_size(px(12.))
                                    .line_height(px(18.))
                                    .cursor_pointer()
                                    .on_click(click(&on_action, HomeAction::CommitRename))
                                    .child("保存"),
                            ),
                    ),
            ),
        );
    }

    if let Some(delete) = &view.delete {
        right = right.child(
            div().absolute().bottom(px(16.)).right(px(16.)).child(
                widgets::dialog(theme)
                    .w(px(360.))
                    .p(px(16.))
                    .gap(px(10.))
                    .child(
                        div()
                            .text_size(px(15.))
                            .line_height(px(22.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(delete.title.to_owned()),
                    )
                    .child(
                        div()
                            .text_size(px(13.))
                            .line_height(px(20.))
                            .text_color(theme.colors.text_secondary)
                            .child(delete.description.to_owned()),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_end()
                            .gap(px(8.))
                            .child(
                                div()
                                    .id("home-project-delete-cancel")
                                    .h(px(28.))
                                    .px(px(12.))
                                    .flex()
                                    .items_center()
                                    .rounded(px(8.))
                                    .text_size(px(12.))
                                    .line_height(px(18.))
                                    .cursor_pointer()
                                    .hover(|style| style.bg(theme.colors.hover_bg))
                                    .on_click(click(&on_action, HomeAction::CancelDelete))
                                    .child(delete.cancel_label.to_owned()),
                            )
                            .child(
                                div()
                                    .id("home-project-delete-confirm")
                                    .h(px(28.))
                                    .px(px(12.))
                                    .flex()
                                    .items_center()
                                    .rounded(px(8.))
                                    .bg(theme.colors.danger)
                                    .text_color(theme.colors.contrast_fg)
                                    .text_size(px(12.))
                                    .line_height(px(18.))
                                    .cursor_pointer()
                                    .on_click(click(&on_action, HomeAction::ConfirmDelete))
                                    .child(delete.confirm_label.to_owned()),
                            ),
                    ),
            ),
        );
    }

    div()
        .relative()
        .size_full()
        .flex()
        .bg(theme.colors.main_bg)
        .text_color(theme.colors.text_base)
        .child(sidebar)
        .child(right)
}

fn session_list<F>(theme: &Theme, body: &HomeBody<'_>, on_action: &F) -> Stateful<Div>
where
    F: Fn(HomeAction, &mut Window, &mut App) + Clone + 'static,
{
    let mut list = div()
        .id("home-sessions-scroll")
        .flex_1()
        .min_h(px(0.))
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap(px(4.))
        .px(px(20.))
        .py(px(12.));

    match body {
        HomeBody::Loading => {
            list = list.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .py(px(24.))
                    .child(widgets::spinner(theme))
                    .child(
                        div()
                            .text_size(px(13.))
                            .line_height(px(20.))
                            .text_color(theme.colors.text_muted)
                            .child("正在加载会话…"),
                    ),
            );
        }
        HomeBody::Error { message } => {
            list = list.child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(8.))
                    .py(px(24.))
                    .child(
                        div()
                            .text_size(px(13.))
                            .line_height(px(20.))
                            .text_color(theme.colors.danger)
                            .child((*message).to_owned()),
                    )
                    .child(
                        div()
                            .id("home-sessions-retry")
                            .h(px(28.))
                            .px(px(12.))
                            .flex()
                            .items_center()
                            .rounded(px(8.))
                            .border(px(1.))
                            .border_color(theme.colors.hairline)
                            .bg(theme.colors.raised_bg)
                            .text_size(px(13.))
                            .line_height(px(20.))
                            .text_color(theme.colors.text_base)
                            .cursor_pointer()
                            .hover(|style| style.bg(theme.colors.hover_bg))
                            .on_click(click(on_action, HomeAction::Retry))
                            .child("重试"),
                    ),
            );
        }
        HomeBody::Empty => {
            list = list.child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(8.))
                    .py(px(48.))
                    .child(
                        div()
                            .text_size(px(14.))
                            .line_height(px(20.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme.colors.text_base)
                            .child("这里还没有内容"),
                    )
                    .child(
                        div()
                            .text_size(px(13.))
                            .line_height(px(20.))
                            .text_color(theme.colors.text_muted)
                            .child("创建一个会话以开始。"),
                    )
                    .child(
                        div()
                            .id("home-empty-new-session")
                            .h(px(28.))
                            .px(px(12.))
                            .flex()
                            .items_center()
                            .rounded(px(8.))
                            .bg(theme.colors.send_bg)
                            .text_size(px(13.))
                            .line_height(px(20.))
                            .text_color(theme.colors.text_base)
                            .cursor_pointer()
                            .hover(|style| style.bg(theme.colors.active_bg))
                            .on_click(click(on_action, HomeAction::NewSession))
                            .child("新会话"),
                    ),
            );
        }
        HomeBody::Ready { groups } => {
            for group in groups.iter() {
                list = list.child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .px(px(4.))
                        .py(px(4.))
                        .child(
                            div()
                                .text_size(px(12.))
                                .line_height(px(18.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(theme.colors.text_muted)
                                .child(group.title.to_owned()),
                        )
                        .child(
                            div()
                                .text_size(px(11.))
                                .line_height(px(16.))
                                .text_color(theme.colors.text_muted)
                                .child(group.count.to_string()),
                        ),
                );
                for session in group.sessions.iter() {
                    list = list.child(session_row(theme, session, on_action));
                }
            }
        }
        HomeBody::Search { query, rows } => {
            if rows.is_empty() {
                list = list.child(
                    div()
                        .p(px(16.))
                        .text_size(px(13.))
                        .line_height(px(20.))
                        .text_color(theme.colors.text_muted)
                        .child(format!("未找到与 {query} 相关的会话")),
                );
            } else {
                let items = rows.iter().map(|row| {
                    widgets::list_row(
                        theme,
                        format!("home-search-{}", row.key),
                        row.label,
                        row.active,
                        false,
                        click(
                            on_action,
                            HomeAction::OpenSession(row.session_id.to_string()),
                        ),
                    )
                    .into_any_element()
                });
                list = list.children(items);
            }
        }
    }

    list
}

fn session_row<F>(
    theme: &Theme,
    session: &SessionRowView<'_>,
    on_action: &F,
) -> AnyElement
where
    F: Fn(HomeAction, &mut Window, &mut App) + Clone + 'static,
{
    if let Some(draft) = session.rename_draft {
        return div()
            .flex()
            .items_center()
            .gap(px(6.))
            .p(px(6.))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .h(px(30.))
                    .px(px(8.))
                    .flex()
                    .items_center()
                    .rounded(px(8.))
                    .bg(theme.colors.main_bg)
                    .border(px(1.))
                    .border_color(theme.colors.hairline)
                    .text_size(px(13.))
                    .line_height(px(20.))
                    .text_color(theme.colors.text_base)
                    .child(draft.to_owned()),
            )
            .child(
                div()
                    .id(format!("home-session-rename-save-{}", session.id))
                    .h(px(28.))
                    .px(px(10.))
                    .flex()
                    .items_center()
                    .rounded(px(8.))
                    .bg(theme.colors.send_bg)
                    .text_size(px(12.))
                    .line_height(px(18.))
                    .cursor_pointer()
                    .on_click(click(on_action, HomeAction::CommitRename))
                    .child("保存"),
            )
            .child(
                div()
                    .id(format!("home-session-rename-cancel-{}", session.id))
                    .h(px(28.))
                    .px(px(10.))
                    .flex()
                    .items_center()
                    .rounded(px(8.))
                    .text_size(px(12.))
                    .line_height(px(18.))
                    .text_color(theme.colors.text_secondary)
                    .cursor_pointer()
                    .hover(|style| style.bg(theme.colors.hover_bg))
                    .on_click(click(on_action, HomeAction::CancelRename))
                    .child("取消"),
            )
            .into_any_element();
    }

    let row = div()
        .id(format!("home-session-{}", session.id))
        .h(px(44.))
        .px(px(10.))
        .flex()
        .flex_col()
        .justify_center()
        .gap(px(1.))
        .rounded(px(8.))
        .cursor_pointer()
        .when(session.open_tab, |el| el.bg(theme.colors.raised_bg))
        .when(!session.open_tab, |el| {
            el.hover(|style| style.bg(theme.colors.hover_bg))
        })
        .on_click(click(
            on_action,
            HomeAction::OpenSession(session.id.to_string()),
        ))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_size(px(13.))
                        .line_height(px(20.))
                        .text_color(theme.colors.text_base)
                        .child(session.title.to_owned()),
                )
                .when(session.pinned, |el| {
                    el.child(
                        div()
                            .text_size(px(11.))
                            .text_color(theme.colors.text_muted)
                            .child("置顶"),
                    )
                }),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .text_size(px(12.))
                .line_height(px(18.))
                .text_color(theme.colors.text_muted)
                .when(session.show_project_name, |el| {
                    el.child(
                        div()
                            .max_w(px(140.))
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(session.project_name.to_owned()),
                    )
                })
                .child(
                    div()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(session.subtitle.to_owned()),
                ),
        );

    let actions = div()
        .id(format!("home-session-menu-trigger-{}", session.id))
        .size(px(24.))
        .flex_shrink_0()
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
            HomeAction::ToggleSessionMenu(session.id.to_string()),
        ))
        .child("⋯");

    let mut container = div()
        .relative()
        .flex()
        .items_center()
        .gap(px(4.))
        .child(div().flex_1().min_w(px(0.)).child(row))
        .child(actions);

    if session.menu_open {
        let menu = widgets::popover(theme)
            .w(px(180.))
            .p(px(4.))
            .child(widgets::list_row(
                theme,
                format!("home-session-action-pin-{}", session.id),
                if session.pinned { "取消置顶" } else { "置顶" },
                false,
                false,
                click(
                    on_action,
                    HomeAction::TogglePin(session.id.to_string()),
                ),
            ))
            .child(widgets::list_row(
                theme,
                format!("home-session-action-archive-{}", session.id),
                "归档",
                false,
                false,
                click(
                    on_action,
                    HomeAction::ArchiveSession(session.id.to_string()),
                ),
            ))
            .child(widgets::list_row(
                theme,
                format!("home-session-action-rename-{}", session.id),
                "重命名",
                false,
                false,
                click(
                    on_action,
                    HomeAction::BeginRename(session.id.to_string()),
                ),
            ));
        container = container.child(
            div()
                .id("home-session-menu")
                .absolute()
                .top(px(28.))
                .left(px(0.))
                .child(menu),
        );
    }

    container.into_any_element()
}

fn click<F>(
    on_action: &F,
    action: HomeAction,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static
where
    F: Fn(HomeAction, &mut Window, &mut App) + Clone + 'static,
{
    let handler = on_action.clone();
    move |_, window, cx| handler(action.clone(), window, cx)
}
