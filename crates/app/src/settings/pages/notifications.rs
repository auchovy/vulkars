// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 通知与音效设置分页（对应 `packages/app/src/settings/notifications`）。

use gpui::{AnyElement, Context, Div, IntoElement, prelude::*};

use ui::theme::Theme;

use crate::settings::Screen;

use super::{
    action_button, controls_row, cycle_button, note, page_body, page_header, row, section, toggle,
};

pub(crate) fn render(screen: &Screen, theme: &Theme, cx: &mut Context<Screen>) -> AnyElement {
    let notifications = screen.settings().notifications.clone();
    let sounds = screen.settings().sounds.clone();
    let options = sound_options();

    let notification_rows = vec![
        row(theme, "智能体", "当智能体完成或需要注意时发送系统通知")
            .child(toggle(
                theme,
                ("settings-notifications-agent", 0),
                notifications.agent,
                |screen, value| screen.edit_settings(|s| s.notifications.agent = value),
                cx,
            ))
            .into_any_element(),
        row(theme, "权限", "当需要权限时发送系统通知")
            .child(toggle(
                theme,
                ("settings-notifications-permissions", 0),
                notifications.permissions,
                |screen, value| screen.edit_settings(|s| s.notifications.permissions = value),
                cx,
            ))
            .into_any_element(),
        row(theme, "问题", "当智能体提问时发送系统通知")
            .child(toggle(
                theme,
                ("settings-notifications-questions", 0),
                notifications.questions,
                |screen, value| screen.edit_settings(|s| s.notifications.questions = value),
                cx,
            ))
            .into_any_element(),
        row(theme, "错误", "发生错误时发送系统通知")
            .child(toggle(
                theme,
                ("settings-notifications-errors", 0),
                notifications.errors,
                |screen, value| screen.edit_settings(|s| s.notifications.errors = value),
                cx,
            ))
            .into_any_element(),
    ];

    let sound_rows = vec![
        sound_row(
            theme,
            0,
            "智能体",
            "当智能体完成或需要注意时播放声音",
            sounds.agent_enabled,
            sounds.agent.clone(),
            sound_label(&options, &sounds.agent),
            |screen, value| screen.edit_settings(|s| s.sounds.agent_enabled = value),
            cx,
        )
        .into_any_element(),
        sound_row(
            theme,
            1,
            "权限",
            "当需要权限时播放声音",
            sounds.permissions_enabled,
            sounds.permissions.clone(),
            sound_label(&options, &sounds.permissions),
            |screen, value| screen.edit_settings(|s| s.sounds.permissions_enabled = value),
            cx,
        )
        .into_any_element(),
        sound_row(
            theme,
            2,
            "问题",
            "当智能体提问时播放声音",
            sounds.questions_enabled,
            sounds.questions.clone(),
            sound_label(&options, &sounds.questions),
            |screen, value| screen.edit_settings(|s| s.sounds.questions_enabled = value),
            cx,
        )
        .into_any_element(),
        sound_row(
            theme,
            3,
            "错误",
            "发生错误时播放声音",
            sounds.errors_enabled,
            sounds.errors.clone(),
            sound_label(&options, &sounds.errors),
            |screen, value| screen.edit_settings(|s| s.sounds.errors_enabled = value),
            cx,
        )
        .into_any_element(),
    ];

    let mut children = vec![
        page_header(
            theme,
            "通知",
            "选择接收通知和播放声音的时机",
        )
        .into_any_element(),
        section(theme, Some("系统通知"), notification_rows).into_any_element(),
        section(theme, Some("音效"), sound_rows).into_any_element(),
        note(theme, "即使关闭系统通知，音效仍会播放。").into_any_element(),
    ];

    if let Some(preview) = screen.sound_preview.clone() {
        children.push(note(theme, format!("正在试听「{preview}」音效")).into_any_element());
    }

    page_body(children).into_any_element()
}

#[allow(clippy::too_many_arguments)]
fn sound_row(
    theme: &Theme,
    index: usize,
    title: &'static str,
    description: &'static str,
    enabled: bool,
    sound_id: String,
    label: String,
    toggle_apply: impl Fn(&mut Screen, bool) + 'static,
    cx: &mut Context<Screen>,
) -> Div {
    let id_for_cycle = sound_id;
    let preview_label = label.clone();
    let controls = controls_row()
        .child(toggle(
            theme,
            ("settings-sounds-enabled", index),
            enabled,
            toggle_apply,
            cx,
        ))
        .child(cycle_button(
            theme,
            ("settings-sounds-pick", index),
            label,
            move |screen| {
                let next = next_sound(&id_for_cycle);
                screen.edit_settings(|s| match index {
                    0 => s.sounds.agent = next,
                    1 => s.sounds.permissions = next,
                    2 => s.sounds.questions = next,
                    _ => s.sounds.errors = next,
                });
            },
            cx,
        ))
        .child(action_button(
            theme,
            ("settings-sounds-preview", index),
            "试听",
            move |screen| {
                screen.sound_preview = Some(preview_label.clone());
            },
            cx,
        ));

    row(theme, title, description).child(controls)
}

fn sound_options() -> Vec<(String, String)> {
    let series: [(&str, u32, &str); 5] = [
        ("alert", 10, "Alert"),
        ("bip-bop", 10, "Bip-bop"),
        ("staplebops", 7, "Staplebops"),
        ("nope", 12, "Nope"),
        ("yup", 6, "Yup"),
    ];
    series
        .into_iter()
        .flat_map(|(prefix, count, name)| {
            (1..=count).map(move |number| {
                (
                    format!("{prefix}-{number:02}"),
                    format!("{name} {number:02}"),
                )
            })
        })
        .collect()
}

fn sound_label(options: &[(String, String)], id: &str) -> String {
    options
        .iter()
        .find(|(option_id, _)| option_id == id)
        .map(|(_, label)| label.clone())
        .unwrap_or_else(|| id.to_string())
}

fn next_sound(current: &str) -> String {
    let options = sound_options();
    let next_index = options
        .iter()
        .position(|(id, _)| id == current)
        .map(|position| (position + 1) % options.len())
        .unwrap_or(0);
    options
        .get(next_index)
        .map(|(id, _)| id.clone())
        .unwrap_or_else(|| current.to_string())
}
