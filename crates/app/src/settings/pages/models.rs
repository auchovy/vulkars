// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 模型设置分页（对应 `packages/app/src/settings/models/models.tsx`）。

use gpui::{AnyElement, ClickEvent, Context, Div, FontWeight, IntoElement, div, prelude::*, px};
use protocol::model::ModelInfo;
use theme::Theme;
use ui::widgets::{BadgeVariant, ButtonVariant, badge, button, empty_state, section_label, switch};

use crate::settings::Screen;

pub(crate) fn render(screen: &Screen, theme: &Theme, cx: &mut Context<Screen>) -> AnyElement {
    let current = match screen.default_model() {
        Some(model) => format!("{}（{}）", model.name, model.provider_id),
        None => "自动选择".to_owned(),
    };
    let current_row = div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(16.))
        .px(px(16.))
        .py(px(12.))
        .min_h(px(56.))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(
                    div()
                        .text_size(px(13.))
                        .line_height(px(20.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.colors.text_base)
                        .child("当前模型"),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .line_height(px(18.))
                        .text_color(theme.colors.text_secondary)
                        .child("在会话中默认使用的模型。"),
                ),
        )
        .child(badge(theme, current, BadgeVariant::Subtle));

    let count = screen.models().len();
    let mut controls = div().flex().items_center().gap(px(8.)).child(
        div()
            .text_size(px(12.))
            .text_color(theme.colors.text_secondary)
            .child(format!("{count} 个模型")),
    );
    if count > 0 {
        controls = controls
            .child(button(
                theme,
                "settings-models-enable-all",
                "启用所有模型",
                ButtonVariant::Secondary,
                false,
                cx.listener(|screen, _: &ClickEvent, _, cx| {
                    screen.set_all_models_visible(true);
                    cx.notify();
                }),
            ))
            .child(button(
                theme,
                "settings-models-disable-all",
                "禁用所有模型",
                ButtonVariant::Secondary,
                false,
                cx.listener(|screen, _: &ClickEvent, _, cx| {
                    screen.set_all_models_visible(false);
                    cx.notify();
                }),
            ));
    }

    let rows: Vec<AnyElement> = screen
        .models()
        .iter()
        .enumerate()
        .map(|(index, model)| model_row(screen, theme, index, model, cx))
        .collect();
    let list = if rows.is_empty() {
        empty_state(
            theme,
            "暂无可用模型",
            "连接提供商后，可用模型会显示在这里。",
        )
        .into_any_element()
    } else {
        card(theme, rows).into_any_element()
    };

    div()
        .flex()
        .flex_col()
        .gap(px(28.))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(10.))
                .child(section_label(theme, "当前模型"))
                .child(card(theme, vec![current_row.into_any_element()])),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(10.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(12.))
                        .child(section_label(theme, "模型"))
                        .child(controls),
                )
                .child(list),
        )
        .into_any_element()
}

/// 卡片容器：圆角、发丝描边与行间分隔线。
fn card(theme: &Theme, rows: Vec<AnyElement>) -> Div {
    let mut column = div()
        .w_full()
        .flex()
        .flex_col()
        .rounded(theme.layout.radius_card)
        .border_1()
        .border_color(theme.colors.hairline)
        .bg(theme.colors.raised_bg)
        .overflow_hidden();
    for (index, row) in rows.into_iter().enumerate() {
        if index > 0 {
            column = column.child(div().w_full().h(px(1.)).bg(theme.colors.hairline));
        }
        column = column.child(row);
    }
    column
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
    let toggle = switch(
        theme,
        ("settings-model-visible", index),
        "",
        visible,
        false,
        cx.listener(move |screen, _: &ClickEvent, _, cx| {
            screen.toggle_model_visible(&toggle_provider, &toggle_model);
            cx.notify();
        }),
    );
    let description = if model.enabled {
        format!("{} · {}", model.provider_id, model.id)
    } else {
        format!("{} · {} · 暂不可用", model.provider_id, model.id)
    };
    let mut row = div()
        .flex()
        .items_center()
        .gap(px(10.))
        .px(px(16.))
        .py(px(12.))
        .min_h(px(56.))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(0.))
                .gap(px(2.))
                .child(
                    div()
                        .text_size(px(13.))
                        .line_height(px(20.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.colors.text_base)
                        .child(model.name.clone()),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .line_height(px(18.))
                        .text_color(theme.colors.text_secondary)
                        .child(description),
                ),
        )
        .child(toggle);
    if is_default {
        row = row.child(badge(theme, "默认", BadgeVariant::Accent));
    } else {
        let set_provider = provider_id;
        let set_model = model_id;
        row = row.child(button(
            theme,
            ("settings-model-default", index),
            "设为默认",
            ButtonVariant::Ghost,
            false,
            cx.listener(move |screen, _: &ClickEvent, _, cx| {
                screen.set_default_model(&set_provider, &set_model);
                cx.notify();
            }),
        ));
    }
    row.into_any_element()
}
