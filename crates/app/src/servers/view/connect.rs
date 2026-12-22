// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 服务器连接表单：全屏连接页与添加/编辑服务器对话框共用字段、方法切换与按钮。

use gpui::{
    App, ClickEvent, CursorStyle, Div, FocusHandle, FontWeight, KeyDownEvent, SharedString,
    Stateful, Window, div, prelude::*, px,
};

use theme::{Theme, ui_rem};

/// 连接表单的字段标识；调用方据此映射自己的字段模型。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldKind {
    Link,
    Url,
    Name,
    Password,
}

/// 单行输入字段视图。
pub struct FieldView<'a> {
    pub id: SharedString,
    pub label: &'a str,
    pub shown: &'a str,
    pub empty: bool,
    pub invalid: bool,
    pub focus: &'a FocusHandle,
}

fn field<K>(theme: &Theme, view: &FieldView<'_>, height: f32, disabled: bool, on_key: K) -> Div
where
    K: Fn(&KeyDownEvent, &mut Window, &mut App) + 'static,
{
    let focus_for_click = view.focus.clone();
    let input = div()
        .id(view.id.clone())
        .h(px(height))
        .px(px(10.))
        .flex()
        .items_center()
        .rounded(theme.layout.menu_item_radius)
        .border(px(1.))
        .border_color(if view.invalid {
            theme.colors.accent
        } else {
            theme.colors.hairline
        })
        .bg(theme.colors.raised_bg)
        .text_size(ui_rem(13.))
        .text_color(if view.empty {
            theme.colors.text_muted
        } else {
            theme.colors.text_base
        })
        .child(view.shown.to_owned());

    let input = if disabled {
        input
    } else {
        input
            .track_focus(view.focus)
            .on_key_down(on_key)
            .on_click(move |_, window, cx| {
                window.focus(&focus_for_click, cx);
            })
    };

    div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .child(
            div()
                .text_size(ui_rem(12.))
                .text_color(theme.colors.text_secondary)
                .child(view.label.to_owned()),
        )
        .child(input)
}

fn method_switch(
    theme: &Theme,
    id: &str,
    prompt: &str,
    action: &str,
    disabled: bool,
    text_size: f32,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .justify_end()
        .gap(px(6.))
        .text_size(px(text_size))
        .child(
            div()
                .text_color(theme.colors.text_muted)
                .child(prompt.to_string()),
        )
        .child(
            div()
                .id(id.to_owned())
                .px(px(8.))
                .py(px(4.))
                .rounded(theme.layout.menu_item_radius)
                .text_color(if disabled {
                    theme.colors.text_muted
                } else {
                    theme.colors.accent
                })
                .when(!disabled, |el| {
                    el.cursor_pointer()
                        .hover(|style| style.bg(theme.colors.hover_bg))
                        .on_click(on_click)
                })
                .child(action.to_string()),
        )
}

fn primary_button(
    theme: &Theme,
    id: &str,
    label: &str,
    height: f32,
    padding_x: Option<f32>,
    text_size: f32,
    enabled: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let button = div()
        .id(id.to_owned())
        .h(px(height))
        .when_some(padding_x, |el, value| el.px(px(value)))
        .flex()
        .items_center()
        .justify_center()
        .rounded(theme.layout.menu_item_radius)
        .bg(theme.colors.accent)
        .text_color(theme.colors.main_bg)
        .text_size(px(text_size))
        .font_weight(FontWeight::MEDIUM)
        .child(label.to_owned())
        .when(!enabled, |el| {
            el.opacity(0.4).cursor(CursorStyle::OperationNotAllowed)
        });

    if enabled {
        button
            .cursor_pointer()
            .hover(|style| style.opacity(0.9))
            .on_click(on_click)
    } else {
        button
    }
}

/// 连接流程关闭后的空白背景。
pub fn closed(_theme: &Theme) -> Div {
    crate::shell::page::panel()
}

fn error_text(theme: &Theme, message: &str) -> Div {
    div()
        .text_size(ui_rem(12.))
        .text_color(theme.colors.accent)
        .child(message.to_string())
}

/// 连接表单中的字段。
pub struct FormField<'a> {
    pub kind: FieldKind,
    pub view: FieldView<'a>,
    pub hint: Option<&'a str>,
    pub error: Option<&'a str>,
}

/// 全屏连接页视图。
pub struct ScreenView<'a> {
    pub description: &'a str,
    pub fields: &'a [FormField<'a>],
    pub disabled: bool,
    pub can_submit: bool,
    pub busy: bool,
    pub error: Option<&'a str>,
    pub method_prompt: &'a str,
    pub method_action: &'a str,
    pub pair_hint: bool,
    /// 功能不可用时的说明提示。
    pub notice: Option<&'a str>,
}

/// 全屏连接页动作。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScreenAction {
    Submit,
    ToggleMethod,
    Back,
}

fn back_button(
    theme: &Theme,
    id: &str,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    div()
        .id(id.to_owned())
        .h(px(32.))
        .w_full()
        .flex()
        .items_center()
        .justify_center()
        .rounded(theme.layout.menu_item_radius)
        .text_size(ui_rem(13.))
        .text_color(theme.colors.text_secondary)
        .cursor_pointer()
        .hover(|style| style.bg(theme.colors.hover_bg))
        .on_click(on_click)
        .child("返回")
}

fn notice_box(theme: &Theme, notice: &str) -> Div {
    div()
        .px(px(10.))
        .py(px(8.))
        .rounded(theme.layout.menu_item_radius)
        .bg(theme.colors.raised_bg)
        .text_size(ui_rem(12.))
        .line_height(ui_rem(18.))
        .text_color(theme.colors.text_secondary)
        .child(notice.to_owned())
}

/// 渲染全屏连接页；字段按键通过 `on_field_key` 回传。
pub fn screen<F, K>(theme: &Theme, view: &ScreenView<'_>, on_action: F, on_field_key: K) -> Div
where
    F: Fn(ScreenAction, &mut Window, &mut App) + Clone + 'static,
    K: Fn(FieldKind, &KeyDownEvent, &mut Window, &mut App) + Clone + 'static,
{
    let mut form = div().w(px(420.)).flex().flex_col().gap(px(16.)).child(
        div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(
                div()
                    .text_size(ui_rem(20.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("连接到这台服务器"),
            )
            .child(
                div()
                    .text_size(ui_rem(13.))
                    .text_color(theme.colors.text_secondary)
                    .child(view.description.to_owned()),
            ),
    );

    if let Some(notice) = view.notice {
        form = form.child(notice_box(theme, notice));
    }

    for field_view in view.fields {
        let handler = on_field_key.clone();
        let kind = field_view.kind;
        form = form.child(field(
            theme,
            &field_view.view,
            36.,
            view.disabled,
            move |event, window, cx| handler(kind, event, window, cx),
        ));
        if let Some(hint) = field_view.hint {
            form = form.child(
                div()
                    .text_size(ui_rem(11.))
                    .text_color(theme.colors.text_muted)
                    .child(hint.to_owned()),
            );
        }
        if let Some(message) = field_view.error {
            form = form.child(error_text(theme, message));
        }
    }

    if let Some(message) = view.error {
        form = form.child(
            div()
                .text_size(ui_rem(12.))
                .text_color(theme.colors.accent)
                .child(message.to_owned()),
        );
    }

    let submit_label = if view.busy {
        "正在检查…"
    } else {
        "连接"
    };
    form = form.child(primary_button(
        theme,
        "server-connect-submit",
        submit_label,
        38.,
        None,
        13.,
        !view.disabled && view.can_submit,
        click(&on_action, ScreenAction::Submit),
    ));
    form = form.child(method_switch(
        theme,
        "server-connect-method",
        view.method_prompt,
        view.method_action,
        view.disabled,
        13.,
        click(&on_action, ScreenAction::ToggleMethod),
    ));
    form = form.child(back_button(
        theme,
        "server-connect-back",
        click(&on_action, ScreenAction::Back),
    ));

    if view.pair_hint {
        form = form.child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .pt(px(4.))
                .child(
                    div()
                        .text_size(ui_rem(12.))
                        .text_color(theme.colors.text_muted)
                        .child("在服务器终端运行以下命令即可获取配对链接和二维码。"),
                )
                .child(
                    div()
                        .px(px(10.))
                        .py(px(8.))
                        .rounded(theme.layout.menu_item_radius)
                        .bg(theme.colors.active_bg)
                        .text_size(ui_rem(12.))
                        .text_color(theme.colors.text_base)
                        .child("vulkara pair"),
                ),
        );
    }

    crate::shell::page::panel()
        .items_center()
        .justify_center()
        .child(form)
}

/// 添加/编辑服务器对话框视图。
pub struct DialogView<'a> {
    pub title: &'a str,
    pub submit_label: &'a str,
    pub signed_out: bool,
    pub fields: &'a [FormField<'a>],
    pub disabled: bool,
    pub can_submit: bool,
    pub method_prompt: &'a str,
    pub method_action: &'a str,
    /// 功能不可用时的说明提示。
    pub notice: Option<&'a str>,
}

/// 服务器对话框动作。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DialogAction {
    Submit,
    ToggleMethod,
    Cancel,
}

/// 渲染添加/编辑服务器对话框；字段按键通过 `on_field_key` 回传。
pub fn dialog<F, K>(theme: &Theme, view: &DialogView<'_>, on_action: F, on_field_key: K) -> Div
where
    F: Fn(DialogAction, &mut Window, &mut App) + Clone + 'static,
    K: Fn(FieldKind, &KeyDownEvent, &mut Window, &mut App) + Clone + 'static,
{
    let mut card = div()
        .w(px(440.))
        .flex()
        .flex_col()
        .gap(px(14.))
        .p(px(20.))
        .rounded(theme.layout.menu_radius)
        .bg(theme.colors.menu_bg)
        .border(px(1.))
        .border_color(theme.colors.menu_border)
        .shadow(theme.menu_shadow())
        .child(
            div()
                .text_size(ui_rem(15.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(view.title.to_owned()),
        );

    if view.signed_out {
        card = card.child(
            div()
                .text_size(ui_rem(12.))
                .text_color(theme.colors.text_secondary)
                .child("此服务器需要重新登录。"),
        );
    }

    if let Some(notice) = view.notice {
        card = card.child(notice_box(theme, notice));
    }

    for field_view in view.fields {
        let handler = on_field_key.clone();
        let kind = field_view.kind;
        card = card.child(field(
            theme,
            &field_view.view,
            34.,
            view.disabled,
            move |event, window, cx| handler(kind, event, window, cx),
        ));
        if let Some(hint) = field_view.hint {
            card = card.child(
                div()
                    .text_size(ui_rem(11.))
                    .text_color(theme.colors.text_muted)
                    .child(hint.to_owned()),
            );
        }
        if let Some(message) = field_view.error {
            card = card.child(error_text(theme, message));
        }
    }

    card = card
        .child(method_switch(
            theme,
            "server-dialog-method",
            view.method_prompt,
            view.method_action,
            view.disabled,
            12.,
            click(&on_action, DialogAction::ToggleMethod),
        ))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(8.))
                .pt(px(4.))
                .child(
                    div()
                        .id("server-dialog-cancel")
                        .h(px(30.))
                        .px(px(12.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(theme.layout.menu_item_radius)
                        .text_size(ui_rem(12.))
                        .text_color(theme.colors.text_secondary)
                        .cursor_pointer()
                        .hover(|style| style.bg(theme.colors.hover_bg))
                        .on_click(click(&on_action, DialogAction::Cancel))
                        .child("取消"),
                )
                .child(primary_button(
                    theme,
                    "server-dialog-submit",
                    view.submit_label,
                    30.,
                    Some(14.),
                    12.,
                    !view.disabled && view.can_submit,
                    click(&on_action, DialogAction::Submit),
                )),
        );

    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(theme.colors.main_bg)
        .text_color(theme.colors.text_base)
        .child(card)
}

fn click<F, A>(on_action: &F, action: A) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static
where
    F: Fn(A, &mut Window, &mut App) + Clone + 'static,
    A: Clone + 'static,
{
    let handler = on_action.clone();
    move |_, window, cx| handler(action.clone(), window, cx)
}
