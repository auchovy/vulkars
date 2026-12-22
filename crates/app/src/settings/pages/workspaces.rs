// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 工作区设置分页；默认环境与工作区列表占位。

use gpui::{AnyElement, Context, IntoElement, prelude::*};

use ui::theme::Theme;

use crate::settings::Screen;
use crate::settings::model::WorkspaceDefaultDestination;

use super::{empty_state, note, page_body, page_header, row, section, segmented};

pub(crate) fn render(screen: &Screen, theme: &Theme, cx: &mut Context<Screen>) -> AnyElement {
    let destination = screen.settings().workspaces.default_destination;

    let default_destination = row(theme, "默认环境", "选择新会话的启动位置").child(segmented(
        theme,
        "settings-workspace-destination",
        destination,
        &[
            (WorkspaceDefaultDestination::Local, "本地目录"),
            (WorkspaceDefaultDestination::New, "新建工作区"),
        ],
        |screen, value| screen.edit_settings(|s| s.workspaces.default_destination = value),
        cx,
    ));

    page_body(vec![
        page_header(theme, "工作区", "查看工作区并管理磁盘使用").into_any_element(),
        section(
            theme,
            Some("默认环境"),
            vec![default_destination.into_any_element()],
        )
        .into_any_element(),
        section(
            theme,
            Some("工作区"),
            vec![
                empty_state(
                    theme,
                    "暂无工作区",
                    "工作区列表与磁盘清理需要服务端接口接入后可用。",
                )
                .into_any_element(),
            ],
        )
        .into_any_element(),
        note(
            theme,
            "默认环境会保存到本机设置；工作区创建、列出与清理由主程序接入后提供。",
        )
        .into_any_element(),
    ])
    .into_any_element()
}
