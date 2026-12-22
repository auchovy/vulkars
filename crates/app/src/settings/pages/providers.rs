// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 提供商设置分页（对应 `packages/app/src/settings/providers`）。

pub(crate) mod state;

use std::collections::BTreeSet;

use gpui::{
    AnyElement, App, ClickEvent, Context, Div, ElementId, FocusHandle, FontWeight, IntoElement,
    SharedString, Stateful, Window, div, prelude::*, px,
};
use protocol::integration::ConnectionStatusKind;
use protocol::model::ProviderInfo;
use theme::{Theme, ui_rem};
use ui::icons::Icon;
use ui::widgets::{
    BadgeVariant, ButtonVariant, SegmentedEvent, SpinnerState, TextInputState, TextInputView,
    badge, button, checkbox, dialog, field_label, hairline, input_box, list_row, overlay, popover,
    segmented, spinner, subtle_button, text_input, vertical_hairline,
};

use crate::settings::Screen;
use crate::settings::view::{divider, group_title};

use state::{
    AccountField, AccountForm, CustomEditor, CustomMode, Discovery, EditorField, ModelScope,
    ProviderAccount, ProviderFocus, ProviderSource,
};

const SKELETON_ROWS: usize = 4;

fn editor_input(
    theme: &Theme,
    id: &'static str,
    value: &str,
    placeholder: &str,
    focus: &FocusHandle,
    masked: bool,
    invalid: bool,
    field: EditorField,
    state: &TextInputState,
    cx: &mut Context<Screen>,
) -> Stateful<Div> {
    let entity = cx.entity();
    let weak = entity.downgrade();
    text_input(
        theme,
        &TextInputView {
            id,
            value,
            placeholder,
            focus,
            masked,
            invalid,
            state,
        },
        entity,
        move |event, _, cx| {
            weak.update(cx, |screen, cx| {
                let handled = screen.editor_field_key(field, event, cx);
                if handled {
                    cx.notify();
                }
                handled
            })
            .unwrap_or(false)
        },
    )
}

fn account_input(
    theme: &Theme,
    id: &'static str,
    value: &str,
    placeholder: &str,
    focus: &FocusHandle,
    masked: bool,
    field: AccountField,
    state: &TextInputState,
    cx: &mut Context<Screen>,
) -> Stateful<Div> {
    let entity = cx.entity();
    let weak = entity.downgrade();
    text_input(
        theme,
        &TextInputView {
            id,
            value,
            placeholder,
            focus,
            masked,
            invalid: false,
            state,
        },
        entity,
        move |event, _, cx| {
            weak.update(cx, |screen, cx| {
                let handled = screen.account_field_key(field, event, cx);
                if handled {
                    cx.notify();
                }
                handled
            })
            .unwrap_or(false)
        },
    )
}

fn account_rename_input(
    theme: &Theme,
    value: &str,
    focus: &FocusHandle,
    state: &TextInputState,
    cx: &mut Context<Screen>,
) -> Stateful<Div> {
    let entity = cx.entity();
    let weak = entity.downgrade();
    text_input(
        theme,
        &TextInputView {
            id: "account-rename-input",
            value,
            placeholder: "",
            focus,
            masked: false,
            invalid: false,
            state,
        },
        entity,
        move |event, _, cx| {
            weak.update(cx, |screen, cx| {
                let handled = screen.account_rename_key(event, cx);
                if handled {
                    cx.notify();
                }
                handled
            })
            .unwrap_or(false)
        },
    )
}

pub(crate) fn render(screen: &Screen, theme: &Theme, cx: &mut Context<Screen>) -> AnyElement {
    let mut sections: Vec<AnyElement> = Vec::new();
    if let Some(error) = screen.providers_page().error.as_ref() {
        sections.push(error_banner(theme, error, cx));
    }
    sections.push(connected_section(screen, theme, cx));
    div()
        .flex()
        .flex_col()
        .children(sections)
        .into_any_element()
}

fn error_banner(theme: &Theme, error: &str, cx: &mut Context<Screen>) -> AnyElement {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.))
        .px(px(14.))
        .py(px(10.))
        .rounded(theme.layout.radius_card)
        .border_1()
        .border_color(theme.colors.danger)
        .child(
            div()
                .text_size(ui_rem(12.))
                .line_height(ui_rem(18.))
                .text_color(theme.colors.danger)
                .child(error.to_owned()),
        )
        .child(
            div()
                .id("providers-error-dismiss")
                .cursor_pointer()
                .on_click(cx.listener(|screen, _: &ClickEvent, _, cx| {
                    screen.dismiss_provider_error();
                    cx.notify();
                }))
                .child(Icon::XmarkSmall.view(12., theme.colors.danger)),
        )
        .into_any_element()
}

fn loading_row(theme: &Theme, id: &'static str, label: &'static str) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .py(px(14.))
        .text_size(ui_rem(12.))
        .line_height(ui_rem(18.))
        .text_color(theme.colors.text_secondary)
        .child(spinner(theme.colors.accent, SpinnerState::Loading, id))
        .child(label)
        .into_any_element()
}

fn error_row(
    theme: &Theme,
    retry_id: &'static str,
    title: &'static str,
    detail: &str,
    retry_label: &'static str,
    on_retry: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .items_start()
        .w_full()
        .gap(px(6.))
        .py(px(14.))
        .child(
            div()
                .text_size(ui_rem(13.))
                .line_height(ui_rem(20.))
                .text_color(theme.colors.text_base)
                .child(title),
        )
        .child(
            div()
                .text_size(ui_rem(12.))
                .line_height(ui_rem(18.))
                .text_color(theme.colors.danger)
                .child(detail.to_owned()),
        )
        .child(button(
            theme,
            retry_id,
            retry_label,
            ButtonVariant::Secondary,
            false,
            on_retry,
        ))
        .into_any_element()
}

fn connected_section(screen: &Screen, theme: &Theme, cx: &mut Context<Screen>) -> AnyElement {
    let page = screen.providers_page();
    let mut rows: Vec<AnyElement> = Vec::new();
    if let Some(error) = page.providers_error.as_ref() {
        rows.push(error_row(
            theme,
            "providers-catalog-retry",
            "无法加载提供商，模型目录没有响应。",
            error,
            "重试",
            cx.listener(|screen, _: &ClickEvent, _, cx| {
                screen.retry_provider_catalog();
                cx.notify();
            }),
        ));
    } else if !page.loaded {
        rows.push(loading_row(
            theme,
            "providers-catalog-loading",
            "正在加载提供商…",
        ));
    } else {
        let mut entries: Vec<AnyElement> = Vec::new();
        if let Some(group) = state::console_group(screen) {
            if let Some(root) = screen
                .providers()
                .iter()
                .find(|provider| provider.id.as_str() == group.root.id.as_str())
            {
                entries.push(console_row(screen, theme, root, &group, cx));
                if page.console_expanded {
                    for member in &group.providers {
                        if member.id == group.root.id {
                            continue;
                        }
                        if let Some(provider) = screen
                            .providers()
                            .iter()
                            .find(|provider| provider.id.as_str() == member.id.as_str())
                        {
                            entries.push(provider_row(screen, theme, provider, None, cx));
                        }
                    }
                }
            }
        }
        for provider in state::displayed_providers(screen) {
            entries.push(provider_row(screen, theme, provider, None, cx));
        }
        if let Some(error) = page.config_error.as_ref() {
            entries.push(error_row(
                theme,
                "providers-config-retry",
                "无法加载配置。在配置加载完成前，自定义提供商不可用。",
                error,
                "重试",
                cx.listener(|screen, _: &ClickEvent, _, cx| {
                    screen.retry_provider_config();
                    cx.notify();
                }),
            ));
        } else if !page.config_loaded {
            entries.push(loading_row(
                theme,
                "providers-config-loading",
                "正在加载配置…",
            ));
        } else {
            let read_only = state::read_only_provider_ids(screen);
            for (index, provider) in state::custom_rows(screen).into_iter().enumerate() {
                entries.push(custom_row(
                    screen,
                    theme,
                    index,
                    provider,
                    read_only.contains(provider.id.as_str()),
                    cx,
                ));
            }
        }
        if entries.is_empty() {
            rows.push(
                ui::widgets::empty_state(
                    theme,
                    "还没有连接提供商",
                    "点击“添加提供商”选择服务或创建自定义端点。",
                )
                .into_any_element(),
            );
        } else {
            for (index, entry) in entries.into_iter().enumerate() {
                if index > 0 {
                    rows.push(divider(theme).into_any_element());
                }
                rows.push(entry);
            }
        }
    }
    div()
        .flex()
        .flex_col()
        .pt(px(16.))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.))
                .child(group_title(theme, "已连接的提供商"))
                .child(button(
                    theme,
                    "provider-add",
                    "添加提供商",
                    ButtonVariant::Secondary,
                    false,
                    cx.listener(|screen, _: &ClickEvent, _, cx| {
                        screen.open_provider_picker();
                        cx.notify();
                    }),
                )),
        )
        .children(rows)
        .into_any_element()
}

fn console_row(
    screen: &Screen,
    theme: &Theme,
    root: &ProviderInfo,
    group: &crate::providers::catalog::ConsoleProviderGroup,
    cx: &mut Context<Screen>,
) -> AnyElement {
    let expanded = screen.providers_page().console_expanded;
    let member_count = group.providers.len();
    let toggle = (member_count > 1).then(|| {
        div()
            .id("provider-console-toggle")
            .size(px(24.))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(6.))
            .cursor_pointer()
            .hover(|style| style.bg(theme.colors.hover_bg))
            .on_click(cx.listener(|screen, _: &ClickEvent, _, cx| {
                screen.toggle_console_expanded();
                cx.notify();
            }))
            .child(if expanded {
                Icon::NewChevronDown
                    .view(14., theme.colors.text_secondary)
                    .into_any_element()
            } else {
                Icon::NewChevronRight
                    .view(14., theme.colors.text_secondary)
                    .into_any_element()
            })
            .into_any_element()
    });
    provider_row(screen, theme, root, toggle, cx)
}

fn provider_row(
    screen: &Screen,
    theme: &Theme,
    provider: &ProviderInfo,
    leading: Option<AnyElement>,
    cx: &mut Context<Screen>,
) -> AnyElement {
    let index = screen
        .providers()
        .iter()
        .position(|item| item.id == provider.id)
        .unwrap_or(0);
    let page = screen.providers_page();
    let integration_id = state::integration_of(provider);
    let integration = state::integration_by_id(screen, &integration_id);
    let accounts = state::accounts_of(integration);
    let source = state::provider_source(screen, provider);
    let attention = state::provider_attention(screen, provider);
    let can_disconnect = state::can_disconnect(screen, provider);
    let can_manage = state::can_manage_accounts(screen, provider);
    let can_store = state::can_store_key(screen, provider);
    let is_custom = source == ProviderSource::Custom;
    let menu_open = page.row_menu.as_deref() == Some(provider.id.as_str());
    let confirming = page
        .disconnect_confirm
        .as_ref()
        .filter(|pending| pending.provider_id == provider.id.as_str());
    let disconnecting = page.disconnecting.contains(provider.id.as_str());
    let read_only = state::read_only_provider_ids(screen).contains(provider.id.as_str());

    let mut top = div()
        .flex()
        .items_center()
        .gap(px(12.))
        .py(px(12.))
        .min_h(px(60.))
        .when_some(leading, |el, leading| el.child(leading))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(0.))
                .gap(px(2.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(
                            div()
                                .text_size(ui_rem(13.))
                                .line_height(ui_rem(20.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(theme.colors.text_base)
                                .child(provider.name.clone()),
                        )
                        .when(
                            attention.as_ref().is_some_and(|status| {
                                status.status == ConnectionStatusKind::NeedsAuth
                            }),
                            |el| el.child(badge(theme, "需要登录", BadgeVariant::Neutral)),
                        )
                        .when(read_only, |el| {
                            el.child(badge(theme, "已在只读配置中配置", BadgeVariant::Subtle))
                        }),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .text_size(ui_rem(12.))
                        .line_height(ui_rem(18.))
                        .text_color(theme.colors.text_secondary)
                        .child(source.label()),
                ),
        );

    if can_manage {
        let provider_id = provider.id.to_string();
        top = top.child(button(
            theme,
            ("provider-manage", index),
            "管理",
            ButtonVariant::Ghost,
            false,
            cx.listener(move |screen, _: &ClickEvent, _, cx| {
                screen.toggle_provider_menu(&provider_id);
                cx.notify();
            }),
        ));
    } else if can_disconnect {
        let provider_clone = provider.clone();
        top = top.child(button(
            theme,
            ("provider-disconnect", index),
            "断开连接",
            ButtonVariant::Ghost,
            disconnecting,
            cx.listener(move |screen, _: &ClickEvent, _, cx| {
                screen.request_provider_disconnect(&provider_clone);
                cx.notify();
            }),
        ));
    }

    let mut body: Vec<AnyElement> = vec![top.into_any_element()];

    if let Some(pending) = confirming {
        body.push(divider(theme).into_any_element());
        body.push(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.))
                .py(px(10.))
                .child(
                    div()
                        .text_size(ui_rem(12.))
                        .line_height(ui_rem(18.))
                        .text_color(theme.colors.text_secondary)
                        .child(format!(
                            "断开 {} 连接？断开连接并删除该提供商保存的全部凭据？",
                            pending.provider_name
                        )),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(subtle_button(
                            theme,
                            ("provider-disconnect-cancel", index),
                            "取消",
                            cx.listener(|screen, _: &ClickEvent, _, cx| {
                                screen.cancel_provider_disconnect();
                                cx.notify();
                            }),
                        ))
                        .child(button(
                            theme,
                            ("provider-disconnect-confirm", index),
                            "断开连接",
                            ButtonVariant::Danger,
                            disconnecting,
                            cx.listener(|screen, _: &ClickEvent, _, cx| {
                                screen.confirm_provider_disconnect();
                                cx.notify();
                            }),
                        )),
                )
                .into_any_element(),
        );
    }

    if menu_open {
        let mut menu = popover(theme, ("provider-menu", index));
        if can_store && !is_custom {
            let integration_for_add = integration_id.clone();
            menu = menu.child(list_row(
                theme,
                ("provider-menu-add-account", index),
                "添加账户…",
                false,
                false,
                cx.listener(move |screen, _: &ClickEvent, _, cx| {
                    screen.close_provider_menu();
                    screen.open_account_form(&integration_for_add);
                    cx.notify();
                }),
            ));
        }
        let provider_for_disconnect = provider.clone();
        menu = menu.child(list_row(
            theme,
            ("provider-menu-disconnect", index),
            "断开连接",
            false,
            false,
            cx.listener(move |screen, _: &ClickEvent, _, cx| {
                screen.request_provider_disconnect(&provider_for_disconnect);
                cx.notify();
            }),
        ));
        body.push(
            div()
                .relative()
                .flex()
                .justify_end()
                .pb(px(10.))
                .child(div().absolute().top(px(0.)).right(px(0.)).child(menu))
                .into_any_element(),
        );
    }

    if can_store && !is_custom {
        body.push(divider(theme).into_any_element());
        body.push(
            div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .py(px(10.))
                .children(account_section(
                    screen,
                    theme,
                    &integration_id,
                    index,
                    &accounts,
                    cx,
                ))
                .into_any_element(),
        );
    }

    div()
        .relative()
        .flex()
        .flex_col()
        .children(body)
        .into_any_element()
}

/// 提供商图标的统一底块。
fn provider_tile(theme: &Theme) -> Div {
    div()
        .size(px(36.))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .rounded(theme.layout.menu_item_radius)
        .border_1()
        .border_color(theme.colors.hairline)
        .bg(theme.colors.active_bg)
}

/// 提供商首字母徽标，作为品牌图标的统一占位。
fn provider_monogram(theme: &Theme, name: &str) -> Div {
    let initial = name
        .chars()
        .next()
        .map(|ch| ch.to_uppercase().collect::<String>())
        .unwrap_or_default();
    provider_tile(theme)
        .text_size(ui_rem(14.))
        .line_height(ui_rem(20.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme.colors.text_base)
        .child(initial)
}

/// 自定义提供商条目的图标底块。
fn custom_provider_tile(theme: &Theme) -> Div {
    provider_tile(theme).child(Icon::Globe.view(16., theme.colors.text_secondary))
}

/// 添加提供商的选择弹窗：自定义提供商第一项，其后是未连接的内置提供商。
pub(crate) fn render_picker(
    screen: &Screen,
    theme: &Theme,
    cx: &mut Context<Screen>,
) -> AnyElement {
    let page = screen.providers_page();
    let custom_ready = page.config_loaded && page.config_error.is_none();
    let mut options: Vec<AnyElement> = vec![picker_option(
        theme,
        "provider-add-custom",
        custom_provider_tile(theme),
        "自定义提供商",
        "通过基础 URL 连接兼容 OpenAI 的自定义端点。",
        custom_ready,
        cx.listener(|screen, _: &ClickEvent, _, cx| {
            screen.close_provider_picker();
            screen.open_create_provider();
            cx.notify();
        }),
    )];
    let providers = state::picker_providers(screen);
    if !providers.is_empty() {
        options.push(divider(theme).into_any_element());
        options.push(
            div()
                .px(px(16.))
                .pt(px(10.))
                .pb(px(2.))
                .text_size(ui_rem(11.))
                .line_height(ui_rem(16.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.colors.text_secondary)
                .child("提供商")
                .into_any_element(),
        );
        for (index, integration) in providers.iter().enumerate() {
            let provider_id = integration.id.clone();
            let provider_name = integration.name.clone();
            options.push(picker_option(
                theme,
                ("provider-add-option", index),
                provider_monogram(theme, integration.name.as_str()),
                integration.name.clone(),
                ai::provider_description(&integration.id)
                    .unwrap_or("")
                    .to_owned(),
                true,
                cx.listener(move |screen, _: &ClickEvent, _, cx| {
                    screen.close_provider_picker();
                    screen.open_provider_connect(&provider_id, &provider_name);
                    cx.notify();
                }),
            ));
        }
    }

    let header = div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.))
        .px(px(20.))
        .pt(px(16.))
        .pb(px(12.))
        .child(
            div()
                .text_size(ui_rem(15.))
                .line_height(ui_rem(22.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.colors.text_base)
                .child("添加提供商"),
        )
        .child(
            div()
                .id("provider-add-close")
                .size(px(28.))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .rounded(theme.layout.menu_item_radius)
                .cursor_pointer()
                .hover(|style| style.bg(theme.colors.hover_bg))
                .on_click(cx.listener(|screen, _: &ClickEvent, _, cx| {
                    screen.close_provider_picker();
                    cx.notify();
                }))
                .child(Icon::XmarkSmall.view(14., theme.colors.text_secondary)),
        );

    overlay(theme, "provider-add-scrim")
        .on_click(cx.listener(|screen, _: &ClickEvent, _, cx| {
            screen.close_provider_picker();
            cx.notify();
        }))
        .child(
            dialog(theme, "provider-add-panel")
                .w(px(420.))
                .max_h(px(540.))
                .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.stop_propagation()))
                .child(header)
                .child(divider(theme))
                .child(
                    div()
                        .id("provider-add-list")
                        .flex_1()
                        .min_h(px(0.))
                        .flex()
                        .flex_col()
                        .py(px(4.))
                        .overflow_y_scroll()
                        .children(options),
                ),
        )
        .into_any_element()
}

fn picker_option(
    theme: &Theme,
    id: impl Into<ElementId>,
    icon: Div,
    title: impl Into<SharedString>,
    description: impl Into<SharedString>,
    enabled: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let title = title.into();
    let description = description.into();
    let title_color = if enabled {
        theme.colors.text_base
    } else {
        theme.colors.text_secondary
    };
    div()
        .id(id)
        .w_full()
        .flex()
        .items_center()
        .gap(px(12.))
        .px(px(16.))
        .py(px(10.))
        .min_h(px(56.))
        .when(enabled, |el| {
            el.cursor_pointer()
                .hover(|style| style.bg(theme.colors.hover_bg))
                .on_click(on_click)
        })
        .child(icon)
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(0.))
                .gap(px(2.))
                .child(
                    div()
                        .text_size(ui_rem(13.))
                        .line_height(ui_rem(20.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(title_color)
                        .child(title),
                )
                .child(
                    div()
                        .text_size(ui_rem(12.))
                        .line_height(ui_rem(18.))
                        .text_color(theme.colors.text_secondary)
                        .child(description),
                ),
        )
        .into_any_element()
}

fn custom_row(
    screen: &Screen,
    theme: &Theme,
    index: usize,
    provider: &ProviderInfo,
    read_only: bool,
    cx: &mut Context<Screen>,
) -> AnyElement {
    let page = screen.providers_page();
    let menu_open = page.row_menu.as_deref() == Some(provider.id.as_str());
    let description = state::custom_provider_by_id(screen, provider.id.as_str())
        .and_then(|custom| custom.base_url)
        .unwrap_or_default();
    let mut top = div()
        .flex()
        .items_center()
        .gap(px(12.))
        .py(px(12.))
        .min_h(px(60.))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(0.))
                .gap(px(2.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(
                            div()
                                .text_size(ui_rem(13.))
                                .line_height(ui_rem(20.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(theme.colors.text_base)
                                .child(provider.name.clone()),
                        )
                        .when(read_only, |el| {
                            el.child(badge(theme, "已在只读配置中配置", BadgeVariant::Subtle))
                        }),
                )
                .child(
                    div()
                        .text_size(ui_rem(12.))
                        .line_height(ui_rem(18.))
                        .text_color(theme.colors.text_secondary)
                        .child(description),
                ),
        );
    let provider_id = provider.id.to_string();
    top = top.child(button(
        theme,
        ("custom-row-menu", index),
        "管理",
        ButtonVariant::Ghost,
        false,
        cx.listener(move |screen, _: &ClickEvent, _, cx| {
            screen.toggle_provider_menu(&provider_id);
            cx.notify();
        }),
    ));
    let mut body: Vec<AnyElement> = vec![top.into_any_element()];
    if menu_open {
        let edit_id = provider.id.to_string();
        let delete_id = provider.id.to_string();
        let menu = popover(theme, ("custom-row-menu-popover", index))
            .child(list_row(
                theme,
                ("custom-row-edit", index),
                "编辑",
                false,
                false,
                cx.listener(move |screen, _: &ClickEvent, _, cx| {
                    screen.open_edit_provider(&edit_id);
                    cx.notify();
                }),
            ))
            .child(list_row(
                theme,
                ("custom-row-delete", index),
                "删除提供商…",
                false,
                false,
                cx.listener(move |screen, _: &ClickEvent, _, cx| {
                    screen.open_delete_custom_dialog(&delete_id);
                    cx.notify();
                }),
            ));
        body.push(
            div()
                .relative()
                .flex()
                .justify_end()
                .pb(px(10.))
                .child(div().absolute().top(px(0.)).right(px(0.)).child(menu))
                .into_any_element(),
        );
    }
    div()
        .relative()
        .flex()
        .flex_col()
        .children(body)
        .into_any_element()
}

fn account_section(
    screen: &Screen,
    theme: &Theme,
    integration_id: &str,
    slot: usize,
    accounts: &[ProviderAccount],
    cx: &mut Context<Screen>,
) -> Vec<AnyElement> {
    let page = screen.providers_page();
    let account_state = &page.accounts;
    let active = state::display_active_id(screen, integration_id, accounts);
    let busy = state::account_busy(screen);
    let adding_here = account_state
        .adding
        .as_ref()
        .filter(|form| form.integration_id == integration_id);
    let mut rows: Vec<AnyElement> = Vec::new();
    for (account_index, account) in accounts.iter().enumerate() {
        rows.push(account_row(
            screen,
            theme,
            integration_id,
            slot,
            account_index,
            account,
            active.as_ref() == Some(&account.id),
            accounts.len() == 1,
            busy,
            cx,
        ));
    }
    if let Some(form) = adding_here {
        rows.push(account_form(screen, theme, form, slot, cx));
    } else {
        let integration_owned = integration_id.to_owned();
        let add_button = button(
            theme,
            ("provider-account-add", slot),
            "添加账户",
            ButtonVariant::Ghost,
            busy,
            cx.listener(move |screen, _: &ClickEvent, _, cx| {
                screen.open_account_form(&integration_owned);
                cx.notify();
            }),
        );
        if accounts.is_empty() {
            rows.push(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.))
                    .child(
                        div()
                            .text_size(ui_rem(12.))
                            .line_height(ui_rem(18.))
                            .text_color(theme.colors.text_secondary)
                            .child("这个提供商还没有保存密钥。"),
                    )
                    .child(add_button)
                    .into_any_element(),
            );
        } else {
            rows.push(
                div()
                    .flex()
                    .items_center()
                    .justify_end()
                    .child(add_button)
                    .into_any_element(),
            );
        }
    }
    if let Some(error) = account_state.error.as_ref() {
        rows.push(
            div()
                .text_size(ui_rem(12.))
                .text_color(theme.colors.danger)
                .child(error.clone())
                .into_any_element(),
        );
    }
    rows
}

fn account_row(
    screen: &Screen,
    theme: &Theme,
    integration_id: &str,
    slot: usize,
    account_index: usize,
    account: &ProviderAccount,
    active: bool,
    is_last: bool,
    busy: bool,
    cx: &mut Context<Screen>,
) -> AnyElement {
    let page = screen.providers_page();
    let account_state = &page.accounts;
    let id = account.id.clone();
    let label = if account.label.is_empty() {
        account.id.to_string()
    } else {
        account.label.clone()
    };
    let renaming = account_state
        .renaming
        .as_ref()
        .filter(|rename| rename.id == id && rename.attempt == 0);
    let menu_open = account_state.menu.as_ref() == Some(&id);
    let confirming = account_state.confirming_remove.as_ref() == Some(&id);
    let revealed = account_state.revealed.contains(&id);

    let mut top = div()
        .relative()
        .flex()
        .items_center()
        .gap(px(8.))
        .min_h(px(30.))
        .child(
            div()
                .id(("provider-account-activate", slot * 100 + account_index))
                .size(px(16.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(999.))
                .border_1()
                .border_color(if active {
                    theme.colors.accent
                } else {
                    theme.colors.border_base
                })
                .cursor_pointer()
                .when(active, |el| {
                    el.child(Icon::NewCheck.view(10., theme.colors.accent))
                })
                .on_click({
                    let integration_owned = integration_id.to_owned();
                    let account_owned = account.clone();
                    cx.listener(move |screen, _: &ClickEvent, _, cx| {
                        screen.activate_account(&integration_owned, &account_owned);
                        cx.notify();
                    })
                }),
        );

    if let Some(rename) = renaming {
        let focus = page.focus.account_rename.clone();
        let input = account_rename_input(
            theme,
            &rename.draft,
            &focus,
            &screen.account_rename_input_state(),
            cx,
        );
        top = top.child(div().flex_1().child(input));
    } else {
        top = top.child(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .flex_1()
                .text_size(ui_rem(13.))
                .text_color(theme.colors.text_base)
                .child(label.clone())
                .when(
                    account
                        .status
                        .as_ref()
                        .is_some_and(|status| status.status == ConnectionStatusKind::NeedsAuth),
                    |el| el.child(badge(theme, "需要登录", BadgeVariant::Neutral)),
                ),
        );
    }

    if let Some(secret) = state::account_secret(screen, &id) {
        let shown = if revealed {
            secret.to_owned()
        } else {
            state::mask_secret(secret)
        };
        top = top.child(
            div()
                .text_size(ui_rem(12.))
                .text_color(theme.colors.text_muted)
                .child(shown),
        );
        let id_owned = id.clone();
        let toggle_label = if revealed { "隐藏" } else { "显示" };
        top = top.child(subtle_button(
            theme,
            ("provider-account-reveal", slot * 100 + account_index),
            toggle_label,
            cx.listener(move |screen, _: &ClickEvent, _, cx| {
                screen.toggle_account_revealed(&id_owned);
                cx.notify();
            }),
        ));
    }

    let menu_id = id.clone();
    top = top.child(
        div()
            .id(("provider-account-menu", slot * 100 + account_index))
            .size(px(24.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(6.))
            .cursor_pointer()
            .hover(|style| style.bg(theme.colors.hover_bg))
            .on_click(cx.listener(move |screen, _: &ClickEvent, _, cx| {
                screen.toggle_account_menu(&menu_id);
                cx.notify();
            }))
            .child(Icon::NewOutlineDots.view(14., theme.colors.text_secondary)),
    );

    if menu_open {
        let rename_id = id.clone();
        let rename_label = label.clone();
        let remove_id = id.clone();
        let menu = popover(
            theme,
            ("provider-account-menu-popover", slot * 100 + account_index),
        )
        .child(list_row(
            theme,
            ("provider-account-rename", slot * 100 + account_index),
            "重命名",
            false,
            false,
            cx.listener(move |screen, _: &ClickEvent, _, cx| {
                screen.close_account_menu();
                screen.request_account_rename(&rename_id, &rename_label);
                cx.notify();
            }),
        ))
        .child(list_row(
            theme,
            ("provider-account-remove", slot * 100 + account_index),
            "移除账户",
            false,
            false,
            cx.listener(move |screen, _: &ClickEvent, _, cx| {
                screen.close_account_menu();
                screen.request_account_remove(&remove_id);
                cx.notify();
            }),
        ));
        top = top.child(div().absolute().top(px(26.)).right(px(0.)).child(menu));
    }

    let mut children: Vec<AnyElement> = vec![top.into_any_element()];

    if confirming {
        let confirm_id = id.clone();
        let message = if is_last {
            format!("移除 {label}？这是唯一的账户，因此该提供商将断开连接并删除其凭据。")
        } else {
            format!("移除 {label} 并删除其保存的凭据？")
        };
        children.push(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.))
                .rounded(px(6.))
                .bg(theme.colors.hover_bg)
                .px(px(8.))
                .py(px(6.))
                .child(
                    div()
                        .text_size(ui_rem(12.))
                        .text_color(theme.colors.text_secondary)
                        .child(message),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .child(subtle_button(
                            theme,
                            ("provider-account-remove-cancel", slot * 100 + account_index),
                            "取消",
                            cx.listener(|screen, _: &ClickEvent, _, cx| {
                                screen.cancel_account_remove();
                                cx.notify();
                            }),
                        ))
                        .child(button(
                            theme,
                            (
                                "provider-account-remove-confirm",
                                slot * 100 + account_index,
                            ),
                            "移除",
                            ButtonVariant::Danger,
                            busy,
                            cx.listener(move |screen, _: &ClickEvent, _, cx| {
                                screen.confirm_account_remove(&confirm_id);
                                cx.notify();
                            }),
                        )),
                )
                .into_any_element(),
        );
    }

    div()
        .flex()
        .flex_col()
        .gap(px(4.))
        .children(children)
        .into_any_element()
}

fn account_form(
    screen: &Screen,
    theme: &Theme,
    form: &AccountForm,
    slot: usize,
    cx: &mut Context<Screen>,
) -> AnyElement {
    let page = screen.providers_page();
    let saving = form.saving;
    let label_input = account_input(
        theme,
        "account-form-label",
        &form.label,
        "名称（可选）",
        &page.focus.account_label,
        false,
        AccountField::Label,
        &screen.account_input_state(AccountField::Label),
        cx,
    );
    let key_input = account_input(
        theme,
        "account-form-key",
        &form.key,
        "API 密钥",
        &page.focus.account_key,
        true,
        AccountField::Key,
        &screen.account_input_state(AccountField::Key),
        cx,
    );
    let save_label = if saving { "保存中…" } else { "保存" };
    div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .pt(px(4.))
        .child(label_input)
        .child(key_input)
        .child(
            div()
                .flex()
                .items_center()
                .justify_end()
                .gap(px(8.))
                .child(subtle_button(
                    theme,
                    ("provider-account-form-cancel", slot),
                    "取消",
                    cx.listener(|screen, _: &ClickEvent, _, cx| {
                        screen.cancel_account_form();
                        cx.notify();
                    }),
                ))
                .child(button(
                    theme,
                    ("provider-account-form-save", slot),
                    save_label,
                    ButtonVariant::Primary,
                    saving || form.key.trim().is_empty(),
                    cx.listener(|screen, _: &ClickEvent, _, cx| {
                        screen.submit_account_form();
                        cx.notify();
                    }),
                )),
        )
        .into_any_element()
}

pub(crate) fn render_editor(
    screen: &Screen,
    theme: &Theme,
    cx: &mut Context<Screen>,
) -> AnyElement {
    let Some(editor) = screen.providers_page().editor.as_ref() else {
        return div().into_any_element();
    };
    let busy = state::editor_busy(editor);
    let mode = editor.mode;
    let title = match mode {
        CustomMode::Create => "添加自定义提供商",
        CustomMode::Edit => "编辑自定义提供商",
    };
    let panel = dialog(theme, "provider-editor-panel")
        .w(px(780.))
        .max_h(px(560.))
        .child(
            div()
                .flex()
                .items_start()
                .justify_between()
                .gap(px(12.))
                .px(px(18.))
                .pt(px(14.))
                .pb(px(10.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(
                            div()
                                .text_size(ui_rem(15.))
                                .line_height(ui_rem(22.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.colors.text_base)
                                .child(title),
                        )
                        .child(
                            div()
                                .text_size(ui_rem(11.))
                                .line_height(ui_rem(16.))
                                .text_color(theme.colors.text_secondary)
                                .child("通过基础 URL 连接任意兼容 OpenAI 的端点。"),
                        ),
                )
                .child(
                    div()
                        .id("provider-editor-close")
                        .size(px(24.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(6.))
                        .cursor_pointer()
                        .hover(|style| style.bg(theme.colors.hover_bg))
                        .on_click(cx.listener(|screen, _: &ClickEvent, _, cx| {
                            screen.request_close_editor();
                            cx.notify();
                        }))
                        .child(Icon::XmarkSmall.view(14., theme.colors.text_secondary)),
                ),
        )
        .child(hairline(theme.colors.hairline))
        .child(
            div()
                .flex()
                .flex_1()
                .min_h(px(0.))
                .child(
                    div()
                        .id("provider-editor-left")
                        .w(px(300.))
                        .flex_shrink_0()
                        .overflow_y_scroll()
                        .px(px(18.))
                        .py(px(14.))
                        .child(editor_left(screen, theme, editor, cx)),
                )
                .child(vertical_hairline(theme.colors.hairline))
                .child(
                    div()
                        .id("provider-editor-right")
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w(px(0.))
                        .overflow_y_scroll()
                        .px(px(18.))
                        .py(px(14.))
                        .child(model_panel(screen, theme, editor, cx)),
                ),
        )
        .child(hairline(theme.colors.hairline))
        .child(editor_footer(screen, theme, editor, busy, cx));

    overlay(theme, "provider-editor-scrim")
        .on_click(cx.listener(|screen, _: &ClickEvent, _, cx| {
            screen.request_close_editor();
            cx.notify();
        }))
        .child(panel)
        .into_any_element()
}

fn editor_left(
    screen: &Screen,
    theme: &Theme,
    editor: &CustomEditor,
    cx: &mut Context<Screen>,
) -> AnyElement {
    let page = screen.providers_page();
    let focus: &ProviderFocus = &page.focus;
    let taken = state::taken_provider_ids(screen);
    let id_error = state::id_error(&editor.draft, &taken, editor.mode);
    let base_error = state::base_url_error(&editor.draft);
    let key_pending = state::editor_key_pending(screen, editor);
    let mode = editor.mode;

    let name_input = editor_input(
        theme,
        "provider-name",
        &editor.draft.name,
        "我的网关",
        &focus.name,
        false,
        false,
        EditorField::Name,
        &screen.editor_input_state(EditorField::Name),
        cx,
    );

    let id_block = if mode == CustomMode::Edit {
        div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(field_label(theme, "提供商 ID"))
            .child(input_box(theme, editor.draft.id.clone()))
            .child(
                div()
                    .text_size(ui_rem(11.))
                    .line_height(ui_rem(16.))
                    .text_color(theme.colors.text_muted)
                    .child("创建后不可修改。"),
            )
            .into_any_element()
    } else {
        let id_input = editor_input(
            theme,
            "provider-id",
            &editor.draft.id,
            "my-gateway",
            &focus.id,
            false,
            editor.touched_id && id_error.is_some(),
            EditorField::Id,
            &screen.editor_input_state(EditorField::Id),
            cx,
        );
        div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(field_label(theme, "提供商 ID"))
            .child(id_input)
            .child(
                div()
                    .text_size(ui_rem(11.))
                    .line_height(ui_rem(16.))
                    .text_color(theme.colors.text_muted)
                    .child("保存为 providers.<id>。"),
            )
            .when(editor.touched_id, |el| {
                el.when_some(id_error, |el, error| {
                    el.child(
                        div()
                            .text_size(ui_rem(11.))
                            .text_color(theme.colors.danger)
                            .child(error),
                    )
                })
            })
            .into_any_element()
    };

    let base_url_input = editor_input(
        theme,
        "provider-base-url",
        &editor.draft.base_url,
        "https://api.example.com/v1",
        &focus.base_url,
        false,
        editor.touched_base_url && base_error.is_some(),
        EditorField::BaseUrl,
        &screen.editor_input_state(EditorField::BaseUrl),
        cx,
    );

    let api_key_placeholder = if mode == CustomMode::Edit {
        "使用已保存的密钥"
    } else {
        "sk-..."
    };
    let api_key_input = editor_input(
        theme,
        "provider-api-key",
        &editor.draft.api_key,
        api_key_placeholder,
        &focus.api_key,
        !editor.api_key_revealed,
        false,
        EditorField::ApiKey,
        &screen.editor_input_state(EditorField::ApiKey),
        cx,
    );
    let reveal_label = if editor.api_key_revealed {
        "隐藏"
    } else {
        "显示"
    };

    let mut details: Vec<AnyElement> = vec![
        div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(field_label(theme, "名称"))
            .child(name_input)
            .into_any_element(),
        id_block,
        div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(field_label(theme, "基础 URL"))
            .child(base_url_input)
            .when(editor.touched_base_url, |el| {
                el.when_some(base_error, |el, error| {
                    el.child(
                        div()
                            .text_size(ui_rem(11.))
                            .text_color(theme.colors.danger)
                            .child(error),
                    )
                })
            })
            .into_any_element(),
        div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(field_label(theme, "API 密钥"))
                    .child(subtle_button(
                        theme,
                        "provider-api-key-reveal",
                        reveal_label,
                        cx.listener(|screen, _: &ClickEvent, _, cx| {
                            screen.editor_toggle_api_key_revealed();
                            cx.notify();
                        }),
                    )),
            )
            .child(api_key_input)
            .child(
                div()
                    .text_size(ui_rem(11.))
                    .line_height(ui_rem(16.))
                    .text_color(theme.colors.text_muted)
                    .child("密钥保存在凭据存储中，不会写入配置。"),
            )
            .when(key_pending, |el| {
                el.child(
                    div()
                        .text_size(ui_rem(11.))
                        .line_height(ui_rem(16.))
                        .text_color(theme.colors.text_secondary)
                        .child("正在读取已保存的密钥…"),
                )
            })
            .into_any_element(),
    ];

    if mode == CustomMode::Edit {
        details.push(
            div()
                .flex()
                .flex_col()
                .gap(px(12.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .child(field_label(theme, "账户"))
                        .when(screen.credentials_loaded(), |el| {
                            el.children(account_section(
                                screen,
                                theme,
                                &editor.draft.id,
                                10_000,
                                &state::accounts_of(state::integration_by_id(
                                    screen,
                                    &editor.draft.id,
                                )),
                                cx,
                            ))
                        })
                        .when(!screen.credentials_loaded(), |el| {
                            el.child(
                                div()
                                    .text_size(ui_rem(12.))
                                    .text_color(theme.colors.text_secondary)
                                    .child("正在读取已保存的密钥…"),
                            )
                        }),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .child(field_label(theme, "危险操作"))
                        .child(
                            div()
                                .text_size(ui_rem(11.))
                                .line_height(ui_rem(16.))
                                .text_color(theme.colors.text_secondary)
                                .child("删除后，该提供商、它的模型和已保存的全部凭据都会移除。"),
                        )
                        .child(button(
                            theme,
                            "provider-editor-delete",
                            "删除提供商…",
                            ButtonVariant::Danger,
                            editor.saving,
                            cx.listener(|screen, _: &ClickEvent, _, cx| {
                                let id = screen
                                    .providers_page()
                                    .editor
                                    .as_ref()
                                    .map(|editor| editor.draft.id.clone())
                                    .unwrap_or_default();
                                screen.open_delete_custom_dialog(&id);
                                cx.notify();
                            }),
                        )),
                )
                .into_any_element(),
        );
    }

    div()
        .flex()
        .flex_col()
        .gap(px(10.))
        .children(details)
        .into_any_element()
}

fn model_panel(
    screen: &Screen,
    theme: &Theme,
    editor: &CustomEditor,
    cx: &mut Context<Screen>,
) -> AnyElement {
    let page = screen.providers_page();
    let focus = &page.focus;
    let saving = editor.saving;
    let key_pending = state::editor_key_pending(screen, editor);
    let loading = matches!(editor.discovery, Discovery::Loading);
    let selected_count = editor.draft.models.len();
    let all_rows = state::all_model_rows(editor);
    let visible = state::model_rows(editor);
    let selected_ids: BTreeSet<&str> = editor.draft.models.iter().map(String::as_str).collect();

    let fetch_label = if loading {
        "正在获取…"
    } else if matches!(editor.discovery, Discovery::Ready(_)) {
        "重新获取"
    } else {
        "获取模型"
    };
    let fetch_disabled = saving || loading || key_pending;

    let search = editor_input(
        theme,
        "provider-model-search",
        &editor.model_query,
        "搜索模型",
        &focus.model_search,
        false,
        false,
        EditorField::ModelSearch,
        &screen.editor_input_state(EditorField::ModelSearch),
        cx,
    );

    let scope_options = [
        format!("全部 {}", all_rows.len()),
        format!("已选 {}", selected_count),
    ];
    let scope_refs: Vec<&str> = scope_options.iter().map(String::as_str).collect();
    let scope_index = match editor.model_scope {
        ModelScope::All => 0,
        ModelScope::Selected => 1,
    };
    let weak = cx.weak_entity();
    let scope = segmented(
        theme,
        "provider-model-scope",
        &scope_refs,
        scope_index,
        None,
        move |event, _, cx| {
            if let SegmentedEvent::Commit(index) = event {
                let scope = if index == 0 {
                    ModelScope::All
                } else {
                    ModelScope::Selected
                };
                let _ = weak.update(cx, |screen, cx| {
                    screen.editor_set_model_scope(scope);
                    cx.notify();
                });
            }
        },
    );

    let visible_ids: Vec<String> = visible.iter().map(|row| row.id.clone()).collect();
    let all_checked = !visible_ids.is_empty()
        && visible_ids
            .iter()
            .all(|id| selected_ids.contains(id.as_str()));
    let select_all_disabled = saving || visible_ids.is_empty();
    let select_all = checkbox(
        theme,
        "provider-model-select-all",
        "全选",
        all_checked,
        select_all_disabled,
        {
            let ids = visible_ids.clone();
            let next = !all_checked;
            cx.listener(move |screen, _: &ClickEvent, _, cx| {
                screen.editor_toggle_visible_models(&ids, next);
                cx.notify();
            })
        },
    );

    let mut list_children: Vec<AnyElement> = Vec::new();
    if loading {
        let skeleton: Vec<AnyElement> = (0..SKELETON_ROWS)
            .map(|_| {
                div()
                    .h(px(28.))
                    .w_full()
                    .rounded(px(6.))
                    .bg(theme.colors.hover_bg)
                    .into_any_element()
            })
            .collect();
        list_children.extend(skeleton);
    } else if let Discovery::Failed { message } = &editor.discovery {
        list_children.push(
            div()
                .flex()
                .flex_col()
                .items_start()
                .gap(px(6.))
                .rounded(px(6.))
                .border_1()
                .border_color(theme.colors.hairline)
                .p(px(10.))
                .child(
                    div()
                        .text_size(ui_rem(12.))
                        .text_color(theme.colors.danger)
                        .child(message.clone()),
                )
                .child(button(
                    theme,
                    "provider-model-retry",
                    "重试",
                    ButtonVariant::Secondary,
                    fetch_disabled,
                    cx.listener(|screen, _: &ClickEvent, _, cx| {
                        screen.editor_start_discovery();
                        cx.notify();
                    }),
                ))
                .into_any_element(),
        );
    } else if visible.is_empty() {
        let (title, description) = if all_rows.is_empty() {
            ("还没有模型", "从端点获取，或手动添加模型 ID。")
        } else if editor.model_scope == ModelScope::Selected {
            ("还没有选择模型", "勾选要使用的模型。")
        } else {
            ("没有匹配的模型", "换个关键词，或手动添加模型 ID。")
        };
        list_children.push(
            div()
                .w_full()
                .h(px(96.))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(2.))
                .child(
                    div()
                        .text_size(ui_rem(13.))
                        .line_height(ui_rem(20.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.colors.text_base)
                        .child(title),
                )
                .child(
                    div()
                        .text_size(ui_rem(11.))
                        .line_height(ui_rem(16.))
                        .text_color(theme.colors.text_muted)
                        .child(description),
                )
                .into_any_element(),
        );
    } else {
        for (index, row) in visible.iter().enumerate() {
            let checked = selected_ids.contains(row.id.as_str());
            let row_id = row.id.clone();
            let next = !checked;
            let check = checkbox(
                theme,
                ("provider-model-check", index),
                row.name.clone(),
                checked,
                saving,
                cx.listener(move |screen, _: &ClickEvent, _, cx| {
                    screen.editor_toggle_model(&row_id, next);
                    cx.notify();
                }),
            );
            let mut row_view = div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .px(px(8.))
                .py(px(3.))
                .rounded(px(6.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(check)
                        .when(row.manual, |el| {
                            el.child(badge(theme, "手动", BadgeVariant::Neutral))
                        }),
                );
            if row.name != row.id {
                row_view = row_view.child(
                    div()
                        .pl(px(28.))
                        .text_size(ui_rem(11.))
                        .text_color(theme.colors.text_muted)
                        .child(row.id.clone()),
                );
            }
            list_children.push(row_view.into_any_element());
        }
    }

    let manual_input = editor_input(
        theme,
        "provider-manual-model",
        &editor.manual_model,
        "添加模型 ID",
        &focus.manual_model,
        false,
        false,
        EditorField::ManualModel,
        &screen.editor_input_state(EditorField::ManualModel),
        cx,
    );

    div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(field_label(theme, "模型"))
                        .child(
                            div()
                                .text_size(ui_rem(11.))
                                .line_height(ui_rem(16.))
                                .text_color(theme.colors.text_muted)
                                .child(format!("已选 {selected_count} 个")),
                        ),
                )
                .child(button(
                    theme,
                    "provider-model-fetch",
                    fetch_label,
                    ButtonVariant::Secondary,
                    fetch_disabled,
                    cx.listener(|screen, _: &ClickEvent, _, cx| {
                        screen.editor_start_discovery();
                        cx.notify();
                    }),
                )),
        )
        .when(key_pending, |el| {
            el.child(
                div()
                    .text_size(ui_rem(11.))
                    .line_height(ui_rem(16.))
                    .text_color(theme.colors.text_secondary)
                    .child("正在读取已保存的密钥…"),
            )
        })
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(div().flex_1().child(search))
                .child(scope),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(select_all)
                .child(
                    div()
                        .text_size(ui_rem(11.))
                        .line_height(ui_rem(16.))
                        .text_color(theme.colors.text_muted)
                        .child(format!("{} 行", visible.len())),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .max_h(px(200.))
                .id("provider-model-list")
                .overflow_y_scroll()
                .children(list_children),
        )
        .when_some(state::models_error(&editor.draft), |el, error| {
            el.child(
                div()
                    .text_size(ui_rem(11.))
                    .line_height(ui_rem(16.))
                    .text_color(theme.colors.danger)
                    .child(error),
            )
        })
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(div().flex_1().child(manual_input))
                .child(button(
                    theme,
                    "provider-model-add-manual",
                    "添加",
                    ButtonVariant::Secondary,
                    saving || editor.manual_model.trim().is_empty(),
                    cx.listener(|screen, _: &ClickEvent, _, cx| {
                        screen.editor_add_manual_model();
                        cx.notify();
                    }),
                )),
        )
        .into_any_element()
}

fn editor_footer(
    screen: &Screen,
    theme: &Theme,
    editor: &CustomEditor,
    busy: bool,
    cx: &mut Context<Screen>,
) -> AnyElement {
    let can_submit = state::editor_can_submit(screen, editor);
    let submit_label = if editor.saving {
        "保存中…"
    } else if editor.mode == CustomMode::Create {
        "创建提供商"
    } else {
        "保存配置"
    };
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.))
        .px(px(18.))
        .py(px(10.))
        .child(
            div()
                .text_size(ui_rem(11.))
                .line_height(ui_rem(16.))
                .text_color(theme.colors.danger)
                .child(editor.error.clone().unwrap_or_default()),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(subtle_button(
                    theme,
                    "provider-editor-cancel",
                    "取消",
                    cx.listener(|screen, _: &ClickEvent, _, cx| {
                        screen.request_close_editor();
                        cx.notify();
                    }),
                ))
                .child(button(
                    theme,
                    "provider-editor-submit",
                    submit_label,
                    ButtonVariant::Primary,
                    !can_submit || busy,
                    cx.listener(|screen, _: &ClickEvent, _, cx| {
                        screen.submit_custom_editor();
                        cx.notify();
                    }),
                )),
        )
        .into_any_element()
}

pub(crate) fn render_delete_dialog(
    screen: &Screen,
    theme: &Theme,
    cx: &mut Context<Screen>,
) -> AnyElement {
    let Some(state) = screen.providers_page().delete_dialog.as_ref() else {
        return div().into_any_element();
    };
    let deleting = state.deleting;
    let name = state.name.clone();
    let provider_id = state.provider_id.clone();
    let models = state.models;
    let accounts = state.accounts;
    let error = state.error.clone();

    let mut content = div()
        .flex()
        .flex_col()
        .gap(px(10.))
        .p(px(20.))
        .child(
            div()
                .text_size(ui_rem(15.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.colors.text_base)
                .child(format!("删除 {name}？")),
        )
        .child(
            div()
                .text_size(ui_rem(12.))
                .text_color(theme.colors.text_secondary)
                .child(format!(
                    "这会从配置中移除 providers.{provider_id}，并删除为其保存的 API 密钥。"
                )),
        );
    if models > 0 {
        content = content.child(
            div()
                .text_size(ui_rem(12.))
                .text_color(theme.colors.text_secondary)
                .child(format!("该提供商声明了 {models} 个模型。")),
        );
    }
    if accounts > 0 {
        content = content.child(
            div()
                .text_size(ui_rem(12.))
                .text_color(theme.colors.text_secondary)
                .child(format!("已为其存储 {accounts} 个 API 密钥。")),
        );
    }
    if let Some(error) = error {
        content = content.child(
            div()
                .text_size(ui_rem(12.))
                .text_color(theme.colors.danger)
                .child(error),
        );
    }
    let confirm_label = if deleting {
        "删除中…"
    } else {
        "删除提供商"
    };
    let panel = dialog(theme, "provider-delete-panel")
        .w(px(400.))
        .child(content)
        .child(hairline(theme.colors.hairline))
        .child(
            div()
                .flex()
                .items_center()
                .justify_end()
                .gap(px(8.))
                .px(px(20.))
                .py(px(12.))
                .child(subtle_button(
                    theme,
                    "provider-delete-cancel",
                    "取消",
                    cx.listener(|screen, _: &ClickEvent, _, cx| {
                        screen.cancel_delete_dialog();
                        cx.notify();
                    }),
                ))
                .child(button(
                    theme,
                    "provider-delete-confirm",
                    confirm_label,
                    ButtonVariant::Danger,
                    deleting,
                    cx.listener(|screen, _: &ClickEvent, _, cx| {
                        screen.confirm_delete_dialog();
                        cx.notify();
                    }),
                )),
        );

    overlay(theme, "provider-delete-scrim")
        .on_click(cx.listener(|screen, _: &ClickEvent, _, cx| {
            screen.cancel_delete_dialog();
            cx.notify();
        }))
        .child(panel)
        .into_any_element()
}

pub(crate) fn render_discard_dialog(
    screen: &Screen,
    theme: &Theme,
    cx: &mut Context<Screen>,
) -> AnyElement {
    if screen.providers_page().editor.is_none() {
        return div().into_any_element();
    }
    let panel = dialog(theme, "provider-discard-panel")
        .w(px(380.))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .p(px(20.))
                .child(
                    div()
                        .text_size(ui_rem(15.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.colors.text_base)
                        .child("放弃修改？"),
                )
                .child(
                    div()
                        .text_size(ui_rem(12.))
                        .text_color(theme.colors.text_secondary)
                        .child("对该提供商所做的修改将丢失。"),
                ),
        )
        .child(hairline(theme.colors.hairline))
        .child(
            div()
                .flex()
                .items_center()
                .justify_end()
                .gap(px(8.))
                .px(px(20.))
                .py(px(12.))
                .child(subtle_button(
                    theme,
                    "provider-discard-cancel",
                    "继续编辑",
                    cx.listener(|screen, _: &ClickEvent, _, cx| {
                        screen.cancel_editor_discard();
                        cx.notify();
                    }),
                ))
                .child(button(
                    theme,
                    "provider-discard-confirm",
                    "放弃修改",
                    ButtonVariant::Danger,
                    false,
                    cx.listener(|screen, _: &ClickEvent, _, cx| {
                        screen.discard_editor_changes();
                        cx.notify();
                    }),
                )),
        );

    overlay(theme, "provider-discard-scrim")
        .on_click(cx.listener(|screen, _: &ClickEvent, _, cx| {
            screen.cancel_editor_discard();
            cx.notify();
        }))
        .child(panel)
        .into_any_element()
}
