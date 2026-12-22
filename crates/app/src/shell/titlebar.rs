// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 应用标题栏：视觉组件在 [`crate::shell::view::titlebar`]，这里只投影状态并接线回调。

use gpui::{AnyElement, App, ClickEvent, Entity, Pixels, Window, prelude::*};

use crate::shell::layout::MainView;
use crate::shell::menu_bar::MenuBar;
use crate::shell::view::titlebar::SessionTitlebarView;
use theme::Theme;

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
    side_panel_width: Pixels,
    side_panel_open: bool,
    sidebar_open: bool,
    empty: bool,
    session: bool,
    main_view: &MainView,
    on_toggle_sidebar: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_review: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_main_view: impl Fn(MainView, &mut Window, &mut App) + Clone + 'static,
) -> AnyElement {
    let view = SessionTitlebarView {
        sidebar_width,
        side_panel_width,
        side_panel_open,
        sidebar_open,
        title,
        workspace,
        branch,
        maximized,
        empty,
        session,
        main_view,
    };
    crate::shell::view::titlebar::render_session(
        theme,
        &view,
        Some(menu_bar.into_any_element()),
        on_toggle_sidebar,
        on_review,
        on_main_view,
    )
}
