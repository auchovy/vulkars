// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 服务器设置分页（对应 `packages/app/src/settings/servers/servers.tsx`）。

use gpui::{AnyElement, Context, IntoElement, prelude::*};

use ui::theme::Theme;

use crate::settings::Screen;

use super::{action_button, chip, note, page_body, page_header, row, section};

const DEMO_SERVERS: &[(&str, &str, bool)] = &[
    ("本地服务器", "http://127.0.0.1:4096", true),
    ("构建服务器", "ssh://build.internal", false),
];

pub(crate) fn render(_screen: &Screen, theme: &Theme, cx: &mut Context<Screen>) -> AnyElement {
    let server_rows: Vec<AnyElement> = DEMO_SERVERS
        .iter()
        .enumerate()
        .map(|(index, (name, address, connected))| {
            let status = if index == 0 {
                "当前"
            } else if *connected {
                "已连接"
            } else {
                "未连接"
            };
            row(theme, *name, *address)
                .child(chip(theme, status))
                .into_any_element()
        })
        .collect();

    let shell = row(
        theme,
        "终端 Shell",
        "选择终端使用的 shell。兼容的 shell 也会用于智能体工具调用。",
    )
    .child(chip(theme, "自动（默认）"));

    page_body(vec![
        page_header(theme, "服务器", "管理服务器连接").into_any_element(),
        section(theme, Some("服务器列表"), server_rows).into_any_element(),
        section(theme, Some("终端"), vec![shell.into_any_element()]).into_any_element(),
        action_button(
            theme,
            ("settings-servers-add", 0),
            "添加服务器",
            |_| {},
            cx,
        )
        .into_any_element(),
        note(
            theme,
            "以上为演示服务器数据，真实的连接管理与配对流程由主程序接入。",
        )
        .into_any_element(),
    ])
    .into_any_element()
}
