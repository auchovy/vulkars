// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 模型供应商连接对话框视觉。

use std::rc::Rc;

use gpui::{
    App, ClickEvent, Div, ElementId, FocusHandle, FontWeight, KeyDownEvent, SharedString, Stateful,
    Window, div, prelude::*, px,
};

use crate::icons::Icon;
use crate::theme::Theme;
use crate::widgets;

/// 入口输入框视图。
pub struct InputView<'a> {
    pub value: &'a str,
    pub placeholder: &'a str,
    pub read_only: bool,
    pub focus: &'a FocusHandle,
}

/// 表单选项视图。
pub struct FormOptionView<'a> {
    pub value: &'a str,
    pub label: &'a str,
    pub description: Option<&'a str>,
}

/// 当前表单字段的交互形态。
pub enum FormControl<'a> {
    Text {
        value: &'a str,
        placeholder: &'a str,
        focus: &'a FocusHandle,
    },
    Select {
        options: &'a [FormOptionView<'a>],
        selected: Option<&'a str>,
        custom_enabled: bool,
        custom_selected: bool,
        custom_text: &'a str,
        custom_placeholder: Option<&'a str>,
        focus: &'a FocusHandle,
    },
    Multiselect {
        options: &'a [FormOptionView<'a>],
        picked: &'a [String],
        custom: bool,
        custom_text: &'a str,
        focus: &'a FocusHandle,
    },
    External {
        url: &'a str,
        opened: bool,
    },
}

/// 当前表单字段视图。
pub struct FormFieldView<'a> {
    pub title: &'a str,
    pub description: Option<&'a str>,
    pub control: FormControl<'a>,
    pub error: Option<&'a str>,
    pub required: bool,
    pub ready: bool,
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
        field: Option<FormFieldView<'a>>,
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
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConnectAction {
    Select(usize),
    Retry,
    SubmitForm,
    SkipFormField,
    PickOption(String),
    PickCustom,
    TogglePick(String),
    AddCustomPick,
    OpenFieldLink,
    OpenBrowser,
    SubmitEntry,
    Back,
    Close,
}

/// 渲染供应商连接对话框；输入框的按键交给 `on_entry_key`。
pub fn render<F, K>(
    theme: &Theme,
    view: &ConnectDialogView<'_>,
    on_action: F,
    on_entry_key: K,
) -> Stateful<Div>
where
    F: Fn(ConnectAction, &mut Window, &mut App) + Clone + 'static,
    K: Fn(&KeyDownEvent, &mut Window, &mut App) + 'static,
{
    let mut body = div().flex().flex_col().gap(px(12.));
    let on_key: Rc<dyn Fn(&KeyDownEvent, &mut Window, &mut App)> = Rc::new(on_entry_key);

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
        ScreenView::Form { field } => {
            if let Some(field) = field {
                body = body.child(render_form_field(theme, field, &on_action, &on_key));
            }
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
                .child(entry_input(theme, "provider-entry", input, on_key.clone()))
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
                .child(entry_input(theme, "provider-entry", input, on_key.clone()))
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
        .id("provider-connect-backdrop")
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(theme.colors.scrim)
        .text_color(theme.colors.text_base)
        .on_click(|_, _, cx| cx.stop_propagation())
        .child(
            div()
                .id("provider-connect-dialog")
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
                .on_click(|_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap(px(8.))
                        .child(
                            div()
                                .text_size(px(15.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(view.title.to_owned()),
                        )
                        .child(
                            div()
                                .id("provider-close")
                                .size(px(28.))
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(theme.layout.menu_item_radius)
                                .cursor_pointer()
                                .hover(|style| style.bg(theme.colors.hover_bg))
                                .on_click(click(&on_action, ConnectAction::Close))
                                .child(Icon::XmarkSmall.view(14., theme.colors.text_secondary)),
                        ),
                )
                .child(body)
                .child(footer),
        )
}

fn entry_input<'a>(
    theme: &Theme,
    id: &'static str,
    input: &InputView<'a>,
    on_key: Rc<dyn Fn(&KeyDownEvent, &mut Window, &mut App)>,
) -> Stateful<Div> {
    let focus_for_click = input.focus.clone();
    let empty = input.value.is_empty();
    let text = if empty {
        input.placeholder.to_owned()
    } else {
        input.value.to_owned()
    };

    div()
        .id(id)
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
                .on_key_down(move |event, window, cx| on_key(event, window, cx))
                .on_click(move |_, window, cx| {
                    window.focus(&focus_for_click, cx);
                })
        })
        .child(text)
}

fn render_form_field<F>(
    theme: &Theme,
    field: &FormFieldView<'_>,
    on_action: &F,
    on_key: &Rc<dyn Fn(&KeyDownEvent, &mut Window, &mut App)>,
) -> Div
where
    F: Fn(ConnectAction, &mut Window, &mut App) + Clone + 'static,
{
    let mut section = div().flex().flex_col().gap(px(12.)).child(
        div()
            .text_size(px(15.))
            .font_weight(FontWeight::MEDIUM)
            .child(field.title.to_owned()),
    );

    if let Some(description) = field.description {
        section = section.child(
            div()
                .text_size(px(13.))
                .text_color(theme.colors.text_secondary)
                .child(description.to_owned()),
        );
    }

    match &field.control {
        FormControl::Text {
            value,
            placeholder,
            focus,
        } => {
            section = section.child(entry_input(
                theme,
                "provider-form-text",
                &InputView {
                    value,
                    placeholder,
                    read_only: false,
                    focus,
                },
                on_key.clone(),
            ));
        }
        FormControl::Select {
            options,
            selected,
            custom_enabled,
            custom_selected,
            custom_text,
            custom_placeholder,
            focus,
        } => {
            let mut list = div().flex().flex_col().gap(px(6.));
            for (index, option) in options.iter().enumerate() {
                let active = !*custom_selected && *selected == Some(option.value);
                list = list.child(option_row(
                    theme,
                    format!("provider-form-option-{index}"),
                    option.label,
                    option.description,
                    active,
                    click(
                        on_action,
                        ConnectAction::PickOption(option.value.to_owned()),
                    ),
                ));
            }
            if *custom_enabled {
                list = list.child(option_row(
                    theme,
                    "provider-form-option-custom".to_owned(),
                    "使用自定义值",
                    None,
                    *custom_selected,
                    click(on_action, ConnectAction::PickCustom),
                ));
                if *custom_selected {
                    list = list.child(entry_input(
                        theme,
                        "provider-form-custom",
                        &InputView {
                            value: custom_text,
                            placeholder: custom_placeholder.unwrap_or("输入自定义值"),
                            read_only: false,
                            focus,
                        },
                        on_key.clone(),
                    ));
                }
            }
            section = section.child(list);
            if !field.required {
                section = section.child(widgets::subtle_button(
                    theme,
                    "provider-form-skip",
                    "跳过",
                    click(on_action, ConnectAction::SkipFormField),
                ));
            }
        }
        FormControl::Multiselect {
            options,
            picked,
            custom,
            custom_text,
            focus,
        } => {
            let mut list = div().flex().flex_col().gap(px(8.));
            for (index, option) in options.iter().enumerate() {
                let checked = picked.iter().any(|item| item == option.value);
                let mut item = div().flex().flex_col().gap(px(2.)).child(widgets::checkbox(
                    theme,
                    SharedString::from(format!("provider-form-pick-{index}")),
                    option.label,
                    checked,
                    false,
                    click(
                        on_action,
                        ConnectAction::TogglePick(option.value.to_owned()),
                    ),
                ));
                if let Some(description) = option.description {
                    item = item.child(
                        div()
                            .pl(px(24.))
                            .text_size(px(12.))
                            .text_color(theme.colors.text_secondary)
                            .child(description.to_owned()),
                    );
                }
                list = list.child(item);
            }
            if *custom {
                let row = div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.))
                    .child(div().flex_1().min_w(px(0.)).child(entry_input(
                        theme,
                        "provider-form-custom",
                        &InputView {
                            value: custom_text,
                            placeholder: "输入自定义值",
                            read_only: false,
                            focus,
                        },
                        on_key.clone(),
                    )))
                    .child(widgets::subtle_button(
                        theme,
                        "provider-form-add-custom",
                        "添加",
                        click(on_action, ConnectAction::AddCustomPick),
                    ));
                list = list.child(row);
            }
            section = section.child(list);
        }
        FormControl::External { url, opened } => {
            section = section
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(theme.colors.text_secondary)
                        .child((*url).to_owned()),
                )
                .child(widgets::accent_button(
                    theme,
                    "provider-form-open-link",
                    if *opened {
                        "再次打开链接"
                    } else {
                        "打开链接"
                    },
                    click(on_action, ConnectAction::OpenFieldLink),
                ));
        }
    }

    if let Some(error) = field.error {
        section = section.child(
            div()
                .text_size(px(12.))
                .text_color(theme.colors.text_secondary)
                .child(error.to_owned()),
        );
    }

    let submit = widgets::accent_button(
        theme,
        "provider-form-next",
        "继续",
        click(on_action, ConnectAction::SubmitForm),
    );
    let submit = if field.ready {
        submit
    } else {
        submit.opacity(0.4)
    };
    section.child(submit)
}

fn option_row(
    theme: &Theme,
    id: impl Into<ElementId>,
    label: &str,
    description: Option<&str>,
    selected: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    div()
        .id(id)
        .w_full()
        .px(px(12.))
        .py(px(8.))
        .flex()
        .flex_col()
        .gap(px(2.))
        .rounded(theme.layout.menu_item_radius)
        .when(selected, |el| el.bg(theme.colors.active_bg))
        .cursor_pointer()
        .hover(|style| style.bg(theme.colors.hover_bg))
        .on_click(on_click)
        .child(
            div()
                .text_size(px(13.))
                .text_color(theme.colors.text_base)
                .child(label.to_owned()),
        )
        .when_some(description, |el, description| {
            el.child(
                div()
                    .text_size(px(12.))
                    .text_color(theme.colors.text_secondary)
                    .child(description.to_owned()),
            )
        })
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
    move |_, window, cx| handler(action.clone(), window, cx)
}
