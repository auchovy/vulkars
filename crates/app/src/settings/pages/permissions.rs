// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 权限设置分页；自动接受权限与项目级覆盖。

use gpui::{AnyElement, Context, IntoElement, prelude::*};

use ui::theme::Theme;

use crate::settings::Screen;

use super::{
    action_button, chip, controls_row, empty_state, note, page_body, page_header, row, section,
    toggle,
};

pub(crate) fn render(screen: &Screen, theme: &Theme, cx: &mut Context<Screen>) -> AnyElement {
    let permissions = screen.settings().permissions.clone();

    let auto_approve = row(
        theme,
        "自动接受权限",
        "无需询问即可批准权限请求。项目可在其设置中覆盖此行为。",
    )
    .child(toggle(
        theme,
        ("settings-auto-accept-permissions", 0),
        permissions.auto_approve,
        |screen, value| screen.edit_settings(|s| s.permissions.auto_approve = value),
        cx,
    ));

    let mut children: Vec<AnyElement> = vec![
        page_header(
            theme,
            "权限",
            "控制工具权限请求的自动批准，并为单个项目设置覆盖。",
        )
        .into_any_element(),
        section(
            theme,
            Some("默认行为"),
            vec![auto_approve.into_any_element()],
        )
        .into_any_element(),
    ];

    if permissions.auto_approve_projects.is_empty() {
        children.push(
            section(
                theme,
                Some("项目覆盖"),
                vec![
                    empty_state(
                        theme,
                        "尚未设置项目覆盖",
                        "未列出的项目使用上方的默认自动接受权限设置。",
                    )
                    .into_any_element(),
                ],
            )
            .into_any_element(),
        );
    } else {
        let mut rows: Vec<AnyElement> = Vec::new();
        for (index, (key, value)) in permissions.auto_approve_projects.iter().enumerate() {
            let removed = key.clone();
            let controls = controls_row()
                .child(chip(
                    theme,
                    if *value {
                        "自动接受"
                    } else {
                        "逐项询问"
                    },
                ))
                .child(action_button(
                    theme,
                    ("settings-permission-remove", index),
                    "移除",
                    move |screen| {
                        let removed = removed.clone();
                        screen.edit_settings(|s| {
                            s.permissions.auto_approve_projects.remove(&removed);
                        });
                    },
                    cx,
                ));
            rows.push(
                row(theme, key.clone(), "项目级权限覆盖")
                    .child(controls)
                    .into_any_element(),
            );
        }
        children.push(section(theme, Some("项目覆盖"), rows).into_any_element());
    }

    children.push(
        note(
            theme,
            "项目覆盖的键由服务器作用域与项目 ID 组合，未列出的项目沿用默认设置。",
        )
        .into_any_element(),
    );

    page_body(children).into_any_element()
}
