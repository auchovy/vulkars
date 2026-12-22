// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 标题栏里的自绘菜单栏（对应 `shell/titlebar/windows-menu.tsx` 的
//! `WindowsMenuBar`）。只平铺 `BAR_MENU_IDS` 里的顶层菜单。
//!
//! 视觉部分位于 [`crate::shell::view::menu_bar`]，这里保存开合状态、焦点与 Esc 监听，
//! 并把 [`MenuBarAction`] 分发给平台菜单数据。

use gpui::{Context, FocusHandle, KeyDownEvent, Render, Window, prelude::*};

use platform::menu::{self, Entry, Platform};

use crate::shell::view::menu_bar::{MenuBarAction, MenuEntryView, MenuItemView, MenuView};

use crate::menu::MenuAction;
use theme::Theme;

pub struct MenuBar {
    open: Option<&'static str>,
    /// 打开菜单后才需要焦点来接收 Esc；`FocusHandle` 只能从 App 创建，
    /// 所以保持 `MenuBar::new()` 零参并在渲染时惰性获取。
    focus: Option<FocusHandle>,
}

impl MenuBar {
    pub fn new() -> Self {
        Self {
            open: None,
            focus: None,
        }
    }

    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    fn ensure_focus(&mut self, cx: &Context<Self>) -> FocusHandle {
        if let Some(focus) = &self.focus {
            return focus.clone();
        }
        let focus = cx.focus_handle();
        self.focus = Some(focus.clone());
        focus
    }

    fn close(&mut self) -> bool {
        self.open.take().is_some()
    }

    fn apply_action(&mut self, action: MenuBarAction, window: &mut Window, cx: &mut Context<Self>) {
        match action {
            MenuBarAction::Toggle(id) => {
                self.open = if self.open == Some(id) {
                    None
                } else {
                    Some(id)
                };
                if self.open.is_some()
                    && let Some(focus) = &self.focus
                {
                    window.focus(focus, cx);
                }
                // 拦住菜单面板的“点外关闭”和标题栏的拖窗监听，切换只需一次状态变更。
                cx.stop_propagation();
                cx.notify();
            }
            MenuBarAction::Hover(id) => {
                if self.open.is_some() && self.open != Some(id) {
                    self.open = Some(id);
                    cx.notify();
                }
            }
            MenuBarAction::Close => {
                if self.close() {
                    cx.stop_propagation();
                    cx.notify();
                }
            }
            MenuBarAction::Select(key) => {
                if menu::find(key).is_some_and(|item| !crate::menu::item_enabled(item)) {
                    return;
                }
                self.close();
                window.dispatch_action(Box::new(MenuAction { id: key }), cx);
                cx.notify();
            }
        }
    }
}

impl Default for MenuBar {
    fn default() -> Self {
        Self::new()
    }
}

impl Render for MenuBar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::from_appearance(window.appearance());
        let focus = self.ensure_focus(cx);
        let on_key_down = cx.listener(|this, event: &KeyDownEvent, _window, cx| {
            if !is_escape(&event.keystroke.key) || !this.close() {
                return;
            }
            // 菜单消费 Esc，避免同时关闭底层对话框或退出全屏。
            cx.stop_propagation();
            cx.notify();
        });
        let menus = menu_views();
        let this = cx.weak_entity();
        let bar =
            crate::shell::view::menu_bar::render(&theme, &menus, self.open, move |action, window, cx| {
                let _ = this.update(cx, |this, cx| this.apply_action(action, window, cx));
            });
        bar.track_focus(&focus).on_key_down(on_key_down)
    }
}

fn menu_views() -> Vec<MenuView> {
    let host = Platform::host();
    menu::bar_menus(host)
        .map(|definition| MenuView {
            id: definition.id,
            label: definition.label,
            entries: definition
                .items
                .iter()
                .map(|entry| match entry {
                    Entry::Separator => MenuEntryView::Separator,
                    Entry::Item(item) => {
                        let enabled = crate::menu::item_enabled(item);
                        MenuEntryView::Item(MenuItemView {
                            key: item.key,
                            label: item.label,
                            // 禁用项不注册快捷键，也不显示会让人误以为可用的快捷键。
                            shortcut: if enabled {
                                item.accelerator(host)
                                    .map(menu::accelerator_label)
                                    .map(Into::into)
                            } else {
                                None
                            },
                            disabled: !enabled,
                        })
                    }
                })
                .collect(),
        })
        .collect()
}

fn is_escape(key: &str) -> bool {
    key.eq_ignore_ascii_case("escape") || key.eq_ignore_ascii_case("esc")
}
