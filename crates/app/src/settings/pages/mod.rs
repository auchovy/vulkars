// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 设置页各分页视图与共享控件接线。
//!
//! 视觉组件位于 [`crate::settings::view`]，这里只把页面状态与 `Context<Screen>` 回调
//! 接线到 ui 组件；各分页只读取 [`Screen`] 上的设置快照，通过 `edit_settings` /
//! `edit_memory` 或分页专用方法回写，不在视图里保存独立状态。

use gpui::{AnyElement, ClickEvent, Context, Div, IntoElement, SharedString, Stateful};

use theme::Theme;

use crate::navigation::SettingsPage;

use super::Screen;

pub(crate) mod about;
pub(crate) mod appearance;
pub(crate) mod experimental;
pub(crate) mod general;
pub(crate) mod keybinds;
pub(crate) mod memory;
pub(crate) mod models;
pub(crate) mod notifications;
pub(crate) mod permissions;
pub(crate) mod providers;
pub(crate) mod servers;
pub(crate) mod trash;
pub(crate) mod workspaces;

/// 页内横向控件组。
pub(crate) fn controls_row() -> Div {
    crate::settings::view::controls_row()
}

/// 搜索框与右侧操作按钮的横向行。
pub(crate) fn search_row(search: impl IntoElement, action: impl IntoElement) -> Div {
    crate::settings::view::search_row(search, action)
}

/// 分页标题与说明。
pub(crate) fn page_header(theme: &Theme, title: &'static str, description: &'static str) -> Div {
    crate::settings::view::page_header(theme, title, description)
}

/// 带可选标题的一组卡片行。
pub(crate) fn section(theme: &Theme, title: Option<&'static str>, rows: Vec<AnyElement>) -> Div {
    crate::settings::view::section(theme, title, rows)
}

/// 一行设置：左侧标题与说明，右侧由调用方追加控件。
pub(crate) fn row(
    theme: &Theme,
    title: impl Into<SharedString>,
    description: impl Into<SharedString>,
) -> Div {
    crate::settings::view::row(theme, title, description)
}

/// 开关控件；点击后把取反后的值交给回调。
pub(crate) fn toggle(
    theme: &Theme,
    id: (&'static str, usize),
    checked: bool,
    apply: impl Fn(&mut Screen, bool) + 'static,
    cx: &mut Context<Screen>,
) -> Stateful<Div> {
    crate::settings::view::toggle(
        theme,
        id,
        checked,
        cx.listener(move |screen, _: &ClickEvent, _, cx| {
            apply(screen, !checked);
            cx.notify();
        }),
    )
}

/// 分段选择控件。
pub(crate) fn segmented<T: Copy + PartialEq + 'static>(
    theme: &Theme,
    id: &'static str,
    selected: T,
    options: &[(T, &'static str)],
    apply: impl Fn(&mut Screen, T) + Copy + 'static,
    cx: &mut Context<Screen>,
) -> Div {
    let entity = cx.weak_entity();
    crate::settings::view::segmented(theme, id, selected, options, move |value, _, cx| {
        entity
            .update(cx, |screen, cx| {
                apply(screen, value);
                cx.notify();
            })
            .ok();
    })
}

/// 文字按钮，用于重置、清除等页内操作。
pub(crate) fn action_button(
    theme: &Theme,
    id: (&'static str, usize),
    label: impl Into<SharedString>,
    apply: impl Fn(&mut Screen) + 'static,
    cx: &mut Context<Screen>,
) -> Stateful<Div> {
    crate::settings::view::action_button(
        theme,
        id,
        label,
        cx.listener(move |screen, _: &ClickEvent, _, cx| {
            apply(screen);
            cx.notify();
        }),
    )
}

/// 跳转到另一设置分页的文字按钮。
pub(crate) fn navigate_button(
    theme: &Theme,
    id: (&'static str, usize),
    label: impl Into<SharedString>,
    page: SettingsPage,
    cx: &mut Context<Screen>,
) -> Stateful<Div> {
    crate::settings::view::navigate_button(
        theme,
        id,
        label,
        cx.listener(move |screen, _: &ClickEvent, _, cx| {
            screen.navigate(page, cx);
        }),
    )
}

/// 下一项循环按钮，用于档位或音效这类固定选项。
pub(crate) fn cycle_button(
    theme: &Theme,
    id: (&'static str, usize),
    label: impl Into<SharedString>,
    apply: impl Fn(&mut Screen) + 'static,
    cx: &mut Context<Screen>,
) -> Stateful<Div> {
    crate::settings::view::cycle_button(
        theme,
        id,
        label,
        cx.listener(move |screen, _: &ClickEvent, _, cx| {
            apply(screen);
            cx.notify();
        }),
    )
}

/// 只读状态标签。
pub(crate) fn chip(theme: &Theme, label: impl Into<SharedString>) -> Div {
    crate::settings::view::chip(theme, label)
}

/// 卡片内的说明文字。
pub(crate) fn note(theme: &Theme, text: impl Into<SharedString>) -> Div {
    crate::settings::view::note(theme, text)
}

/// 空状态卡片。
pub(crate) fn empty_state(theme: &Theme, title: &'static str, description: &'static str) -> Div {
    crate::settings::view::empty_state(theme, title, description)
}

/// 页面内容的纵向容器。
pub(crate) fn page_body(children: Vec<AnyElement>) -> Div {
    crate::settings::view::page_body(children)
}
