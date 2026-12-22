// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 模型设置分页（对应 `packages/app/src/settings/models/models.tsx`）。

use gpui::{AnyElement, ClickEvent, Context, IntoElement, prelude::*};

use protocol::model::ModelInfo;
use theme::Theme;

use crate::navigation::SettingsPage;
use crate::settings::Screen;

use super::{
    action_button, chip, controls_row, empty_state, navigate_button, note, page_body, page_header,
    row, section,
};

pub(crate) fn render(screen: &Screen, theme: &Theme, cx: &mut Context<Screen>) -> AnyElement {
    let current = match screen.default_model() {
        Some(model) => format!("{}（{}）", model.name, model.provider_id),
        None => "自动选择".to_owned(),
    };
    let current_model =
        row(theme, "当前模型", "在会话中默认使用的模型。").child(chip(theme, current));

    let actions = if screen.models().is_empty() {
        controls_row().child(chip(theme, "暂无可配置的模型"))
    } else {
        controls_row()
            .child(action_button(
                theme,
                ("settings-models-enable-all", 0),
                "启用所有模型",
                |screen| screen.set_all_models_visible(true),
                cx,
            ))
            .child(action_button(
                theme,
                ("settings-models-disable-all", 0),
                "禁用所有模型",
                |screen| screen.set_all_models_visible(false),
                cx,
            ))
    };
    let visibility = row(theme, "模型可见性", "启用或禁用模型中显示的全部模型。").child(actions);

    let model_rows: Vec<AnyElement> = screen
        .models()
        .iter()
        .enumerate()
        .map(|(index, model)| model_row(screen, theme, index, model, cx))
        .collect();
    let list_rows = if model_rows.is_empty() {
        vec![
            empty_state(
                theme,
                "暂无可用模型",
                "连接提供商后，可用模型会显示在这里。",
            )
            .into_any_element(),
        ]
    } else {
        model_rows
    };
    let mut section_rows = vec![visibility.into_any_element()];
    section_rows.extend(list_rows);

    page_body(vec![
        page_header(theme, "模型", "配置默认模型与模型可见性。").into_any_element(),
        section(
            theme,
            Some("当前模型"),
            vec![current_model.into_any_element()],
        )
        .into_any_element(),
        section(theme, Some("模型列表"), section_rows).into_any_element(),
        controls_row()
            .child(navigate_button(
                theme,
                ("settings-models-providers", 0),
                "管理提供商",
                SettingsPage::Providers,
                cx,
            ))
            .into_any_element(),
        note(
            theme,
            "模型目录由当前连接的服务器提供；可见性保存在本机，默认模型写入全局配置。",
        )
        .into_any_element(),
    ])
    .into_any_element()
}

fn model_row(
    screen: &Screen,
    theme: &Theme,
    index: usize,
    model: &ModelInfo,
    cx: &mut Context<Screen>,
) -> AnyElement {
    let provider_id = model.provider_id.to_string();
    let model_id = model.id.clone();
    let visible = screen.is_model_visible(&provider_id, &model_id);
    let is_default = screen
        .default_model()
        .is_some_and(|default| default.provider_id == model.provider_id && default.id == model.id);

    let toggle_provider = provider_id.clone();
    let toggle_model = model_id.clone();
    let on_toggle = cx.listener(move |screen, _: &ClickEvent, _, cx| {
        screen.toggle_model_visible(&toggle_provider, &toggle_model);
        cx.notify();
    });
    let switch = crate::settings::view::toggle(theme, ("settings-model-visible", index), visible, on_toggle);

    let description = if model.enabled {
        format!("{} · {}", model.provider_id, model.id)
    } else {
        format!("{} · {} · 暂不可用", model.provider_id, model.id)
    };
    let mut view = row(theme, model.name.clone(), description).child(switch);
    if is_default {
        view = view.child(chip(theme, "默认"));
    } else {
        let set_provider = provider_id;
        let set_model = model_id;
        view = view.child(action_button(
            theme,
            ("settings-model-default", index),
            "设为默认",
            move |screen| screen.set_default_model(&set_provider, &set_model),
            cx,
        ));
    }
    view.into_any_element()
}
