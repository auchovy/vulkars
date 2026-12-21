// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 实验性功能设置分页（对应 `packages/app/src/settings/experimental`）。

use gpui::{AnyElement, Context, IntoElement, prelude::*};

use ui::theme::Theme;

use crate::settings::Screen;

use super::{note, page_body, page_header, row, section, toggle};

pub(crate) fn render(screen: &Screen, theme: &Theme, cx: &mut Context<Screen>) -> AnyElement {
    let general = screen.settings().general.clone();
    let experimental = screen.settings().experimental.clone();

    let new_question_ui = row(
        theme,
        "新版问题界面",
        "预览以键盘为优先的问题停靠栏。",
    )
    .child(toggle(
        theme,
        ("settings-new-question-ui", 0),
        general.new_question_ui,
        |screen, value| screen.edit_settings(|s| s.general.new_question_ui = value),
        cx,
    ));

    let cross_device_share = row(
        theme,
        "跨设备共享",
        "通过分发服务在你的多台电脑之间共享会话。",
    )
    .child(toggle(
        theme,
        ("settings-cross-device-share", 0),
        experimental.cross_device_share,
        |screen, value| screen.edit_settings(|s| s.experimental.cross_device_share = value),
        cx,
    ));

    page_body(vec![
        page_header(theme, "实验", "尝试实验性功能").into_any_element(),
        section(
            theme,
            Some("实验性功能"),
            vec![
                new_question_ui.into_any_element(),
                cross_device_share.into_any_element(),
            ],
        )
        .into_any_element(),
        note(theme, "实验性功能可能随时更改或移除，且默认保持关闭。").into_any_element(),
    ])
    .into_any_element()
}
