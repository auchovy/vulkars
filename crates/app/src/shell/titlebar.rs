// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 应用标题栏：视觉组件在 [`crate::shell::view::titlebar`]，这里只投影状态并接线回调。

use gpui::{AnyElement, App, ClickEvent, Entity, Pixels, Window, prelude::*};

use crate::shell::menu_bar::MenuBar;
use crate::shell::view::titlebar::{SessionTitlebarView, TitlebarView};
use theme::Theme;

pub fn render(
    theme: &Theme,
    streaming: bool,
    maximized: bool,
    menu_bar: Entity<MenuBar>,
    on_restart: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    render_with_sidebar(
        theme,
        streaming,
        maximized,
        menu_bar,
        theme.layout.sidebar_width,
        |_, _, _| {},
        on_restart,
    )
}

/// 带侧栏宽度与开合回调的标题栏变体：侧栏拖拽后左段宽度需要同步，
/// 侧栏开关按钮的点击交给壳层切换布局状态。
pub fn render_with_sidebar(
    theme: &Theme,
    streaming: bool,
    maximized: bool,
    menu_bar: Entity<MenuBar>,
    sidebar_width: Pixels,
    on_toggle_sidebar: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_restart: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let view = TitlebarView {
        sidebar_width,
        streaming,
        maximized,
    };
    crate::shell::view::titlebar::render(
        theme,
        &view,
        Some(menu_bar.into_any_element()),
        on_toggle_sidebar,
        on_restart,
    )
}

/// 会话页标题栏：视觉与尺寸细节见 [`crate::shell::view::titlebar::render_session`]。
pub fn render_session(
    theme: &Theme,
    title: &str,
    workspace: Option<&str>,
    branch: Option<&str>,
    _busy: bool,
    maximized: bool,
    menu_bar: Entity<MenuBar>,
    sidebar_width: Pixels,
    sidebar_open: bool,
    empty: bool,
    session: bool,
    on_toggle_sidebar: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_review: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let view = SessionTitlebarView {
        sidebar_width,
        sidebar_open,
        title,
        workspace,
        branch,
        maximized,
        empty,
        session,
    };
    crate::shell::view::titlebar::render_session(
        theme,
        &view,
        Some(menu_bar.into_any_element()),
        on_toggle_sidebar,
        on_review,
    )
}
