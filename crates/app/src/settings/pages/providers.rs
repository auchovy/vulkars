// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 提供商设置分页（对应 `packages/app/src/settings/providers`）。

use gpui::{AnyElement, Context, IntoElement, KeyDownEvent, div, prelude::*, px};

use protocol::credential::CredentialValue;
use protocol::model::ProviderInfo;
use ui::theme::Theme;

use crate::settings::Screen;

use super::{action_button, chip, controls_row, empty_state, note, page_body, page_header, row, section};

const POPULAR_PROVIDERS: &[(&str, &str, &str)] = &[
    ("openai", "OpenAI", "通过 API 密钥连接，使用 GPT 系列模型。"),
    (
        "anthropic",
        "Anthropic",
        "通过 API 密钥连接，使用 Claude 系列模型。",
    ),
    (
        "google",
        "Google Gemini",
        "通过 API 密钥连接，使用 Gemini 系列模型。",
    ),
    (
        "openrouter",
        "OpenRouter",
        "通过单一 API 密钥访问多家模型提供商。",
    ),
];

pub(crate) fn render(screen: &Screen, theme: &Theme, cx: &mut Context<Screen>) -> AnyElement {
    let mut connected_rows: Vec<AnyElement> = screen
        .providers()
        .iter()
        .enumerate()
        .map(|(index, provider)| provider_row(screen, theme, index, provider, cx))
        .collect();
    if let Some(provider_id) = screen.connect_provider() {
        connected_rows.push(connect_row(screen, theme, provider_id, cx));
    }
    let connected_rows = if connected_rows.is_empty() {
        vec![empty_state(
            theme,
            "没有可用的提供商",
            "服务器返回的提供商目录为空。",
        )
        .into_any_element()]
    } else {
        connected_rows
    };

    let credential_rows: Vec<AnyElement> = screen
        .credentials()
        .iter()
        .enumerate()
        .map(|(index, entry)| {
            let label = if entry.label.is_empty() {
                entry.id.to_string()
            } else {
                entry.label.clone()
            };
            let kind = match &entry.value {
                CredentialValue::Key { .. } => "API 密钥",
                CredentialValue::OAuth { .. } => "OAuth 登录",
                CredentialValue::External { .. } => "外部凭据",
            };
            let description = format!("{} · {} · {}", entry.integration_id, kind, entry.id);
            let mut view = row(theme, label, description);
            if entry.active {
                view = view.child(chip(theme, "当前"));
            } else {
                let id = entry.id.clone();
                view = view.child(action_button(
                    theme,
                    ("settings-credential-activate", index),
                    "激活",
                    move |screen| screen.activate_credential(id.clone()),
                    cx,
                ));
            }
            let id = entry.id.clone();
            view = view.child(action_button(
                theme,
                ("settings-credential-delete", index),
                "删除",
                move |screen| screen.delete_credential(id.clone()),
                cx,
            ));
            view.into_any_element()
        })
        .collect();
    let credential_rows = if credential_rows.is_empty() {
        vec![empty_state(
            theme,
            "暂无已保存的凭据",
            "连接提供商后，API 密钥与账户会显示在这里。",
        )
        .into_any_element()]
    } else {
        credential_rows
    };

    let popular_rows: Vec<AnyElement> = POPULAR_PROVIDERS
        .iter()
        .enumerate()
        .map(|(index, (id, name, description))| {
            let configured = screen
                .providers()
                .iter()
                .find(|provider| provider.id.as_str() == *id);
            match configured {
                Some(provider) => {
                    let title = provider.name.clone();
                    let mut view = row(theme, title, *description);
                    let integration_id = integration_of(provider);
                    if has_active_credential(screen, &integration_id) {
                        view = view.child(chip(theme, "已连接"));
                        view = view.child(action_button(
                            theme,
                            ("settings-popular-disconnect", index),
                            "断开",
                            move |screen| screen.disconnect_provider(&integration_id),
                            cx,
                        ));
                    } else {
                        view = view.child(chip(theme, "未连接"));
                        let provider_id = provider.id.to_string();
                        view = view.child(action_button(
                            theme,
                            ("settings-popular-connect", index),
                            "连接",
                            move |screen| screen.begin_connect(&provider_id),
                            cx,
                        ));
                    }
                    view.into_any_element()
                }
                None => row(theme, *name, *description)
                    .child(chip(theme, "未配置"))
                    .into_any_element(),
            }
        })
        .collect();

    page_body(vec![
        page_header(theme, "提供商", "管理提供商连接与 API 密钥。").into_any_element(),
        section(theme, Some("提供商目录"), connected_rows).into_any_element(),
        section(theme, Some("已保存的凭据"), credential_rows).into_any_element(),
        section(theme, Some("热门提供商"), popular_rows).into_any_element(),
        note(
            theme,
            "提供商目录与凭据存储由当前连接的服务器提供；密钥只保存到服务器凭据存储。",
        )
        .into_any_element(),
    ])
    .into_any_element()
}

fn integration_of(provider: &ProviderInfo) -> String {
    provider
        .integration_id
        .clone()
        .unwrap_or_else(|| provider.id.to_string())
}

fn has_active_credential(screen: &Screen, integration_id: &str) -> bool {
    screen
        .credentials()
        .iter()
        .any(|entry| entry.integration_id == integration_id && entry.active)
}

fn provider_row(
    screen: &Screen,
    theme: &Theme,
    index: usize,
    provider: &ProviderInfo,
    cx: &mut Context<Screen>,
) -> AnyElement {
    let integration_id = integration_of(provider);
    let connected = has_active_credential(screen, &integration_id);
    let description = format!("{} · {}", provider.id, integration_id);
    let mut view = row(theme, provider.name.clone(), description);
    if connected {
        view = view.child(chip(theme, "已连接"));
        let integration = integration_id;
        view = view.child(action_button(
            theme,
            ("settings-provider-disconnect", index),
            "断开",
            move |screen| screen.disconnect_provider(&integration),
            cx,
        ));
    } else {
        view = view.child(chip(theme, "未连接"));
        let provider_id = provider.id.to_string();
        view = view.child(action_button(
            theme,
            ("settings-provider-connect", index),
            "连接",
            move |screen| screen.begin_connect(&provider_id),
            cx,
        ));
    }
    view.into_any_element()
}

fn connect_row(
    screen: &Screen,
    theme: &Theme,
    provider_id: &str,
    cx: &mut Context<Screen>,
) -> AnyElement {
    let provider_name = screen
        .providers()
        .iter()
        .find(|provider| provider.id.as_str() == provider_id)
        .map(|provider| provider.name.clone())
        .unwrap_or_else(|| provider_id.to_owned());
    let focus = screen.connect_focus().clone();
    let focus_click = focus.clone();
    let empty = screen.connect_input().is_empty();
    let text = if empty {
        "输入 API 密钥".to_owned()
    } else {
        screen.connect_input().to_owned()
    };
    let input = div()
        .id("settings-provider-key")
        .w(px(240.))
        .h(px(30.))
        .px_3()
        .flex()
        .items_center()
        .rounded_md()
        .border_1()
        .border_color(theme.colors.hairline)
        .bg(theme.colors.main_bg)
        .text_size(px(13.))
        .text_color(if empty {
            theme.colors.text_muted
        } else {
            theme.colors.text_base
        })
        .track_focus(&focus)
        .on_key_down(cx.listener(|screen, event: &KeyDownEvent, _, cx| {
            if screen.on_connect_key(event) {
                cx.notify();
            }
        }))
        .on_click(move |_, window, cx| {
            window.focus(&focus_click, cx);
        })
        .child(text);
    let actions = controls_row()
        .child(input)
        .child(action_button(
            theme,
            ("settings-provider-save", 0),
            "保存",
            |screen| screen.submit_connect(),
            cx,
        ))
        .child(action_button(
            theme,
            ("settings-provider-cancel", 0),
            "取消",
            |screen| screen.cancel_connect(),
            cx,
        ));
    row(
        theme,
        format!("连接 {provider_name}"),
        "输入 API 密钥，保存后立即创建并激活凭据。",
    )
    .child(actions)
    .into_any_element()
}
