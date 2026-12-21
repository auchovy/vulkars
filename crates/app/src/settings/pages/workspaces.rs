// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 工作区设置分页；默认环境与工作区列表占位。

use gpui::{AnyElement, Context, IntoElement, prelude::*};

use ui::theme::Theme;

use crate::settings::model::WorkspaceDefaultDestination;
use crate::settings::Screen;

use super::{action_button, empty_state, note, page_body, page_header, row, section, segmented};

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

    let cleanup = row(
        theme,
        "磁盘清理",
        "具有未合并更改、关联会话或活动位置的工作区将被保留。",
    )
    .child(action_button(
        theme,
        ("settings-workspaces-clean", 0),
        "删除所有工作区",
        |_| {},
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
                    "没有工作区",
                    "新建工作区后，可以在这里查看并清理磁盘占用。",
                )
                .into_any_element(),
                cleanup.into_any_element(),
            ],
        )
        .into_any_element(),
        note(
            theme,
            "删除工作区会永久移除对应目录和分支；当前没有可清理的工作区。",
        )
        .into_any_element(),
    ])
    .into_any_element()
}
