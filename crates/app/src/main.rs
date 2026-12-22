// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use gpui::App;
use gpui_platform::application;

use app::editor;
use app::menu;
use app::root::{install_actions, open_window};
use app::runtime::server::launch;

fn main() {
    // 在打开窗口前确保本机后端可用，避免首屏数据请求全部失败。
    launch::ensure_started();
    application().run(|cx: &mut App| {
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                launch::shutdown();
                cx.quit();
            }
        })
        .detach();

        menu::install(cx);
        install_actions(cx);
        editor::init(cx);
        open_window(cx);
        cx.activate(true);
    });
    launch::shutdown();
}
