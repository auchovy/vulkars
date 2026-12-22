// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 服务器设置分页（对应 `packages/app/src/settings/servers/servers.tsx`）。

use gpui::{AnyElement, Context, IntoElement, prelude::*};

use ui::theme::Theme;

use crate::settings::Screen;

use super::{chip, empty_state, note, page_body, page_header, row, section};

pub(crate) fn render(_screen: &Screen, theme: &Theme, _cx: &mut Context<Screen>) -> AnyElement {
    let shell = row(
        theme,
        "终端 Shell",
        "终端当前使用系统默认 shell，暂不支持自定义。",
    )
    .child(chip(theme, "自动（默认）"));

    page_body(vec![
        page_header(theme, "服务器", "管理服务器连接").into_any_element(),
        section(
            theme,
            Some("服务器列表"),
            vec![
                empty_state(
                    theme,
                    "没有服务器",
                    "服务器连接管理尚未接入，当前仅使用启动时配置的连接。",
                )
                .into_any_element(),
            ],
        )
        .into_any_element(),
        section(theme, Some("终端"), vec![shell.into_any_element()]).into_any_element(),
        note(
            theme,
            "服务器列表、添加与配对流程需要主程序接入连接管理后可用。",
        )
        .into_any_element(),
    ])
    .into_any_element()
}
