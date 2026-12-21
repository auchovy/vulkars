// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 模型供应商连接对话框视觉。

use gpui::{
    App, ClickEvent, Div, FocusHandle, FontWeight, KeyDownEvent, SharedString, Stateful, Window,
    div, prelude::*, px,
};

use crate::theme::Theme;
use crate::widgets;

/// 入口输入框视图。
pub struct InputView<'a> {
    pub value: &'a str,
    pub placeholder: &'a str,
    pub read_only: bool,
    pub focus: &'a FocusHandle,
}

/// 对话框各步骤的投影。
pub enum ScreenView<'a> {
    Methods {
        methods: &'a [&'a str],
    },
    EnvironmentOnly,
    Busy,
    Failed {
        error: &'a str,
    },
    Form {
        title: &'a str,
    },
    Key {
        description: &'a str,
        input: InputView<'a>,
        submitting: bool,
        error: Option<&'a str>,
    },
    Code {
        description: &'a str,
        input: InputView<'a>,
        submitting: bool,
        error: Option<&'a str>,
    },
    Browser {
        description: &'a str,
        status: &'a str,
        code: Option<&'a str>,
    },
    Command {
        output: &'a str,
        status: &'a str,
    },
}

/// 对话框视图。
pub struct ConnectDialogView<'a> {
    pub title: &'a str,
    pub can_back: bool,
    pub screen: ScreenView<'a>,
}

/// 对话框动作。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConnectAction {
    Select(usize),
    Retry,
    SubmitForm,
    OpenBrowser,
    SubmitEntry,
    Back,
}

/// 渲染供应商连接对话框；入口输入框的按键交给 `on_entry_key`。
pub fn render<F, K>(
    theme: &Theme,
    view: &ConnectDialogView<'_>,
    on_action: F,
    on_entry_key: K,
) -> Div
where
    F: Fn(ConnectAction, &mut Window, &mut App) + Clone + 'static,
    K: Fn(&KeyDownEvent, &mut Window, &mut App) + 'static,
{
    let mut body = div().flex().flex_col().gap(px(12.));

    match &view.screen {
        ScreenView::Methods { methods } => {
            body = body.child(
                div()
                    .text_size(px(13.))
                    .text_color(theme.colors.text_secondary)
                    .child("选择登录方式"),
            );
            for (index, method) in methods.iter().enumerate() {
                body = body.child(
                    div()
                        .id(SharedString::from(format!("provider-method-{index}")))
                        .h(px(36.))
                        .px(px(12.))
                        .flex()
                        .items_center()
                        .rounded(theme.layout.menu_item_radius)
                        .text_size(px(13.))
                        .text_color(theme.colors.text_base)
                        .cursor_pointer()
                        .hover(|style| style.bg(theme.colors.hover_bg))
                        .on_click(click(&on_action, ConnectAction::Select(index)))
                        .child((*method).to_owned()),
                );
            }
        }
        ScreenView::EnvironmentOnly => {
            body = body.child(
                div()
                    .text_size(px(13.))
                    .text_color(theme.colors.text_secondary)
                    .child("该提供商仅支持通过环境变量配置。"),
            );
        }
        ScreenView::Busy => {
            body = body.child(
                div()
                    .text_size(px(13.))
                    .text_color(theme.colors.text_secondary)
                    .child("正在连接…"),
            );
        }
        ScreenView::Failed { error } => {
            body = body
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(theme.colors.text_base)
                        .child(format!("连接失败：{error}")),
                )
                .child(widgets::accent_button(
                    theme,
                    "provider-retry",
                    "重试",
                    click(&on_action, ConnectAction::Retry),
                ));
        }
        ScreenView::Form { title } => {
            body = body
                .child(
                    div()
                        .text_size(px(14.))
                        .font_weight(FontWeight::MEDIUM)
                        .child((*title).to_owned()),
                )
                .child(widgets::accent_button(
                    theme,
                    "provider-form-next",
                    "继续",
                    click(&on_action, ConnectAction::SubmitForm),
                ));
        }
        ScreenView::Key {
            description,
            input,
            submitting,
            error,
        } => {
            body = body
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(theme.colors.text_secondary)
                        .child((*description).to_owned()),
                )
                .child(entry_input(theme, input, on_entry_key))
                .when_some(*error, |el, message| {
                    el.child(
                        div()
                            .text_size(px(12.))
                            .text_color(theme.colors.text_secondary)
                            .child(message.to_owned()),
                    )
                })
                .child(entry_submit(theme, "继续", *submitting, &on_action));
        }
        ScreenView::Code {
            description,
            input,
            submitting,
            error,
        } => {
            body = body
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(theme.colors.text_secondary)
                        .child((*description).to_owned()),
                )
                .child(widgets::accent_button(
                    theme,
                    "provider-open-browser",
                    "打开浏览器",
                    click(&on_action, ConnectAction::OpenBrowser),
                ))
                .child(entry_input(theme, input, on_entry_key))
                .when_some(*error, |el, message| {
                    el.child(
                        div()
                            .text_size(px(12.))
                            .text_color(theme.colors.text_secondary)
                            .child(message.to_owned()),
                    )
                })
                .child(entry_submit(theme, "提交授权码", *submitting, &on_action));
        }
        ScreenView::Browser {
            description,
            status,
            code,
        } => {
            body = body
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(theme.colors.text_secondary)
                        .child((*description).to_owned()),
                )
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(theme.colors.text_base)
                        .child((*status).to_owned()),
                )
                .when_some(*code, |el, code| {
                    el.child(
                        div()
                            .p(px(8.))
                            .rounded(theme.layout.menu_item_radius)
                            .bg(theme.colors.active_bg)
                            .text_size(px(13.))
                            .child(code.to_owned()),
                    )
                })
                .child(widgets::accent_button(
                    theme,
                    "provider-open-browser",
                    "打开浏览器",
                    click(&on_action, ConnectAction::OpenBrowser),
                ));
        }
        ScreenView::Command { output, status } => {
            body = body
                .when(!output.is_empty(), |el| {
                    el.child(
                        div()
                            .p(px(8.))
                            .rounded(theme.layout.menu_item_radius)
                            .bg(theme.colors.active_bg)
                            .text_size(px(12.))
                            .child((*output).to_owned()),
                    )
                })
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(theme.colors.text_secondary)
                        .child((*status).to_owned()),
                );
        }
    }

    let footer = div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .pt(px(4.))
        .when(view.can_back, |el| {
            el.child(widgets::subtle_button(
                theme,
                "provider-back",
                "返回",
                click(&on_action, ConnectAction::Back),
            ))
        })
        .when(!view.can_back, |el| el.child(div()));

    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(theme.colors.main_bg)
        .text_color(theme.colors.text_base)
        .child(
            div()
                .w(px(480.))
                .flex()
                .flex_col()
                .gap(px(12.))
                .p(px(20.))
                .rounded(theme.layout.menu_radius)
                .bg(theme.colors.menu_bg)
                .border(px(1.))
                .border_color(theme.colors.menu_border)
                .shadow(theme.menu_shadow())
                .child(
                    div()
                        .text_size(px(15.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(view.title.to_owned()),
                )
                .child(body)
                .child(footer),
        )
}

fn entry_input<'a>(
    theme: &Theme,
    input: &InputView<'a>,
    on_key: impl Fn(&KeyDownEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let focus_for_click = input.focus.clone();
    let empty = input.value.is_empty();
    let text = if empty {
        input.placeholder.to_owned()
    } else {
        input.value.to_owned()
    };

    div()
        .id("provider-entry")
        .h(px(32.))
        .px(px(10.))
        .flex()
        .items_center()
        .rounded(theme.layout.menu_item_radius)
        .border(px(1.))
        .border_color(theme.colors.hairline)
        .bg(theme.colors.raised_bg)
        .text_size(px(13.))
        .text_color(if empty {
            theme.colors.text_muted
        } else {
            theme.colors.text_base
        })
        .when(!input.read_only, |el| {
            el.track_focus(input.focus)
                .on_key_down(on_key)
                .on_click(move |_, window, cx| {
                    window.focus(&focus_for_click, cx);
                })
        })
        .child(text)
}

fn entry_submit<F>(
    theme: &Theme,
    label: &'static str,
    submitting: bool,
    on_action: &F,
) -> Stateful<Div>
where
    F: Fn(ConnectAction, &mut Window, &mut App) + Clone + 'static,
{
    let button = widgets::accent_button(
        theme,
        "provider-submit",
        label,
        click(on_action, ConnectAction::SubmitEntry),
    );

    if submitting {
        button.opacity(0.4)
    } else {
        button
    }
}

fn click<F>(
    on_action: &F,
    action: ConnectAction,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static
where
    F: Fn(ConnectAction, &mut Window, &mut App) + Clone + 'static,
{
    let handler = on_action.clone();
    move |_, window, cx| handler(action, window, cx)
}
