// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 终端面板外壳与错误提示覆盖层；画布与交互由调用方负责。

use gpui::{App, ClickEvent, Div, Stateful, Window, div, prelude::*, px};

use crate::module;
use theme::{Theme, ui_rem};

/// 终端屏幕容器：铺满、相对定位、终端底色与文本光标。
pub fn screen(theme: &Theme) -> Stateful<Div> {
    div()
        .id("terminal-screen")
        .relative()
        .size_full()
        .bg(theme.colors.terminal_bg)
        .cursor_text()
}

/// 终端左上角错误提示；点击“重新启动”触发 `on_restart`。
pub fn error_overlay(
    theme: &Theme,
    message: &str,
    on_restart: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Div {
    div()
        .absolute()
        .top(px(8.))
        .left(px(8.))
        .flex()
        .flex_col()
        .items_start()
        .gap(px(8.))
        .child(
            div()
                .text_size(ui_rem(12.))
                .line_height(ui_rem(16.))
                .text_color(theme.colors.text_muted)
                .child(message.to_owned()),
        )
        .child(module::neutral_button(
            theme,
            "terminal-restart",
            "重新启动",
            None,
            false,
            on_restart,
        ))
}
