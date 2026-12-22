// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 桌面菜单安装与动作分发（对应 `shell/commands/desktop-menu.ts` 与
//! `main/native/menu.ts`）。
//!
//! macOS 使用 GPUI 的原生菜单栏，Windows 等平台在标题栏自绘，但两者共用同一份
//! [`platform::menu`] 数据与 [`MenuAction`] 分发路径。

use gpui::{Action, App, Context, KeyBinding, Menu, MenuItem, OsAction, Window};

use platform::menu::{self, Entry, Platform, Role};

use crate::settings::model::FontSizeStep;

/// 菜单项被选中或按下快捷键时派发的动作；`id` 对应菜单条目的键。
#[derive(Clone, PartialEq, Eq, Action)]
#[action(namespace = menu, no_json)]
pub struct MenuAction {
    pub id: &'static str,
}

/// 安装平台菜单与快捷键。macOS 先注册快捷键再设置原生菜单，因为菜单项的
/// 快捷键文本由 keymap 反查得到。
pub fn install(cx: &mut App) {
    let host = Platform::host();
    let mut bindings = menu::visible_menus(host)
        .flat_map(|definition| definition.items)
        .filter_map(|entry| match entry {
            Entry::Item(item) => item
                .accelerator(host)
                .filter(|_| item_enabled(item))
                // macOS 的原生编辑角色由系统直接处理，绑到自定义动作会覆盖撤销/复制等行为。
                .filter(|_| item.role.and_then(os_action).is_none())
                // Windows 的编辑快捷键交给焦点编辑器处理，避免覆盖文本框行为。
                .filter(|_| host != Platform::Windows || !item.key.starts_with("edit."))
                .map(|keystroke| KeyBinding::new(keystroke, MenuAction { id: item.key }, None)),
            Entry::Separator => None,
        })
        .collect::<Vec<_>>();
    bindings.push(KeyBinding::new(
        "ctrl-shift-`",
        MenuAction { id: "terminal.new" },
        None,
    ));
    // macOS 上 Shift+` 的按键字符是 `~`，且 GPUI 会清除 shift 修饰位。
    bindings.push(KeyBinding::new(
        "ctrl-~",
        MenuAction { id: "terminal.new" },
        None,
    ));
    if host == Platform::Windows {
        bindings.push(KeyBinding::new(
            "ctrl-`",
            MenuAction {
                id: "terminal.toggle",
            },
            None,
        ));
    }
    // 侧栏与右侧面板折叠快捷键，与命令注册表里的 keybind 一致。
    bindings.push(KeyBinding::new(
        if host == Platform::Macos {
            "cmd-shift-b"
        } else {
            "ctrl-shift-b"
        },
        MenuAction {
            id: "sidebar.toggle",
        },
        None,
    ));
    bindings.push(KeyBinding::new(
        if host == Platform::Macos {
            "cmd-shift-r"
        } else {
            "ctrl-shift-r"
        },
        MenuAction {
            id: "review.toggle",
        },
        None,
    ));
    // 放大键的 `+` 需要按 Shift 才敲得出来，平台层会把 Shift 修饰位清掉、
    // 把键变成 `+`，所以得为这个键面再绑一份，否则 `ctrl-+` 匹配不上。
    bindings.push(KeyBinding::new(
        if host == Platform::Macos {
            "cmd-+"
        } else {
            "ctrl-+"
        },
        MenuAction {
            id: "view.zoomIn",
        },
        None,
    ));
    cx.bind_keys(bindings);

    if host == Platform::Macos {
        let menus = menu::visible_menus(host).map(build_menu);
        cx.set_menus(menus);
    }

    cx.on_action::<MenuAction>(perform);
}

/// 菜单项在当前平台是否有实际处理；未实现的条目灰显且不注册快捷键。
pub(crate) fn item_enabled(item: &menu::Item) -> bool {
    if item.href.is_some() {
        return true;
    }
    if item.role.and_then(os_action).is_some() {
        return Platform::host() == Platform::Macos || item.key == "edit.paste";
    }
    matches!(
        item.key,
        "settings.open"
            | "terminal.toggle"
            | "terminal.new"
            | "terminal.clear"
            | "sidebar.toggle"
            | "review.toggle"
            | "app.relaunch"
            | "hide"
            | "hideOthers"
            | "unhide"
            | "quit"
            | "window.new"
            | "window.close"
            | "window.minimize"
            | "window.toggleMaximize"
            | "view.toggleFullscreen"
            | "view.zoomIn"
            | "view.zoomOut"
            | "view.resetZoom"
    )
}

fn build_menu(definition: &'static menu::Menu) -> Menu {
    Menu::new(definition.label).items(definition.items.iter().map(build_item))
}

fn build_item(entry: &'static Entry) -> MenuItem {
    match entry {
        Entry::Separator => MenuItem::separator(),
        Entry::Item(item) => {
            let action = MenuAction { id: item.key };
            if !item_enabled(item) {
                return MenuItem::action(item.label, action).disabled(true);
            }
            match item.role.and_then(os_action) {
                Some(os_action) => MenuItem::os_action(item.label, action, os_action),
                None => MenuItem::action(item.label, action),
            }
        }
    }
}

fn os_action(role: Role) -> Option<OsAction> {
    match role {
        Role::Undo => Some(OsAction::Undo),
        Role::Redo => Some(OsAction::Redo),
        Role::Cut => Some(OsAction::Cut),
        Role::Copy => Some(OsAction::Copy),
        Role::Paste => Some(OsAction::Paste),
        Role::SelectAll => Some(OsAction::SelectAll),
        _ => None,
    }
}

fn perform(action: &MenuAction, cx: &mut App) {
    if menu::find(action.id).is_some_and(|item| !item_enabled(item)) {
        return;
    }
    // 终端快捷键动作不一定出现在菜单数据里，先于菜单项查找分发。
    match action.id {
        "settings.open" => {
            with_active_root(cx, |app, _, cx| app.open_settings(cx));
            cx.stop_propagation();
            return;
        }
        "edit.paste" => {
            with_active_root(cx, |app, window, cx| app.paste_composer(window, cx));
            cx.stop_propagation();
            return;
        }
        "terminal.toggle" => {
            with_active_root(cx, |app, window, cx| {
                app.toggle_terminal(window, cx);
            });
            cx.stop_propagation();
            return;
        }
        "terminal.new" => {
            with_active_root(cx, |app, window, cx| {
                app.new_terminal(window, cx);
            });
            cx.stop_propagation();
            return;
        }
        "terminal.clear" => {
            with_active_root(cx, |app, _, cx| app.clear_terminal(cx));
            cx.stop_propagation();
            return;
        }
        "sidebar.toggle" => {
            with_active_root(cx, |app, _, cx| app.toggle_sidebar(cx));
            cx.stop_propagation();
            return;
        }
        "view.zoomIn" | "view.zoomOut" | "view.resetZoom" => {
            let step = match action.id {
                "view.zoomIn" => FontSizeStep::Larger,
                "view.zoomOut" => FontSizeStep::Smaller,
                _ => FontSizeStep::Reset,
            };
            with_active_root(cx, move |app, _, cx| app.step_font_size(step, cx));
            cx.stop_propagation();
            return;
        }
        "review.toggle" => {
            with_active_root(cx, |app, _, cx| app.toggle_side_panel(cx));
            cx.stop_propagation();
            return;
        }
        _ => {}
    }
    let Some(item) = menu::find(action.id) else {
        return;
    };
    if let Some(href) = item.href {
        cx.open_url(href);
        return;
    }
    match action.id {
        "app.relaunch" => cx.restart(),
        "hide" => cx.hide(),
        "hideOthers" => cx.hide_other_apps(),
        "unhide" => cx.unhide_other_apps(),
        "quit" => cx.quit(),
        "window.new" => crate::root::open_window(cx),
        "window.close" => with_active_window(cx, |window| window.remove_window()),
        "window.minimize" => with_active_window(cx, |window| window.minimize_window()),
        "window.toggleMaximize" => with_active_window(cx, |window| window.zoom_window()),
        "view.toggleFullscreen" => with_active_window(cx, |window| window.toggle_fullscreen()),
        _ => {}
    }
}

fn with_active_window(cx: &mut App, run: impl FnOnce(&mut Window)) {
    let Some(handle) = cx.active_window() else {
        return;
    };
    let _ = handle.update(cx, |_, window, _| run(window));
}

fn with_active_root(
    cx: &mut App,
    run: impl FnOnce(&mut crate::root::VulkarsApp, &mut Window, &mut Context<crate::root::VulkarsApp>)
    + 'static,
) {
    let Some(handle) = cx.active_window() else {
        return;
    };
    let Some(handle) = handle.downcast::<crate::root::VulkarsApp>() else {
        return;
    };
    // 菜单动作派发时窗口正被 update_window_erased 借出，立即更新根视图会命中
    // "window not found"；推迟到本轮效果结束、窗口归还后再更新。
    cx.defer(move |cx| {
        let _ = handle.update(cx, |app, window, cx| run(app, window, cx));
    });
}
