// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 问题表单停靠卡片。

use gpui::{AnyElement, App, FontWeight, Window, div, prelude::*, px};

use theme::{Theme, ui_rem};
use ui::icons::Icon;
use ui::widgets::{TextInputView, text_input};

use super::DockAction;
use super::QuestionInput;
use super::dock::{action_button, dock_frame, dock_header};

pub struct QuestionDockView<'a> {
    pub form_id: &'a str,
    pub session_id: &'a str,
    pub title: &'a str,
    pub total: usize,
    pub tab: usize,
    pub field: Option<QuestionFieldView<'a>>,
    pub custom: &'a str,
    pub custom_on: bool,
    pub complete: bool,
    /// 提交通道尚未接入时的只读原因；存在时选项、翻页与提交按钮禁用并展示提示。
    pub unavailable: Option<&'a str>,
}

pub struct QuestionFieldView<'a> {
    pub label: &'a str,
    pub required: bool,
    pub multi: bool,
    pub options: Vec<QuestionOptionView<'a>>,
}

pub struct QuestionOptionView<'a> {
    pub value: &'a str,
    pub label: &'a str,
    pub selected: bool,
}

pub(super) fn render_dock<F>(
    theme: &Theme,
    view: &QuestionDockView<'_>,
    on_action: &F,
    question_input: Option<QuestionInput<'_>>,
) -> AnyElement
where
    F: Fn(DockAction, &mut Window, &mut App) + Clone + 'static,
{
    let total = view.total;
    let tab = view.tab;
    let disabled = view.unavailable.is_some();
    let mut frame = dock_frame(theme);
    let subtitle = if total > 1 {
        format!("第 {} / {total} 题", tab + 1)
    } else {
        view.session_id.to_owned()
    };
    frame = frame.child(dock_header(theme, view.title, Some(&subtitle)));
    if let Some(reason) = view.unavailable {
        frame = frame.child(
            div()
                .text_size(ui_rem(12.))
                .line_height(ui_rem(18.))
                .text_color(theme.colors.text_muted)
                .child(reason.to_owned()),
        );
    }
    if let Some(field) = &view.field {
        frame = frame.child(
            div()
                .text_size(ui_rem(12.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.colors.text_base)
                .child(format!(
                    "{}{}",
                    field.label,
                    if field.required { " *" } else { "" }
                )),
        );
        let options = field
            .options
            .iter()
            .enumerate()
            .map(|(option_index, option)| {
                let id = format!("question-{}-{tab}-{option_index}", view.form_id);
                let on_action = on_action.clone();
                let value = option.value.to_owned();
                action_button(
                    theme,
                    &id,
                    option.label,
                    option.selected,
                    !disabled,
                    move |_, window, cx| {
                        on_action(
                            DockAction::QuestionOption {
                                field: tab,
                                value: value.clone(),
                            },
                            window,
                            cx,
                        );
                    },
                )
                .into_any_element()
            })
            .collect::<Vec<_>>();
        frame = frame.child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(8.))
                .children(options),
        );
        if let Some(input) = question_input {
            frame = frame.child(custom_row(theme, view, field, on_action, input));
        }
    }
    let mut buttons = div().flex().items_center().gap(px(8.));
    if total > 1 {
        let prev = on_action.clone();
        buttons = buttons.child(action_button(
            theme,
            &format!("question-prev-{}", view.form_id),
            "上一题",
            false,
            !disabled && tab > 0,
            move |_, window, cx| prev(DockAction::QuestionTab(-1), window, cx),
        ));
        let next = on_action.clone();
        buttons = buttons.child(action_button(
            theme,
            &format!("question-next-{}", view.form_id),
            "下一题",
            false,
            !disabled && tab + 1 < total,
            move |_, window, cx| next(DockAction::QuestionTab(1), window, cx),
        ));
    }
    let cancel = on_action.clone();
    buttons = buttons.child(action_button(
        theme,
        &format!("question-cancel-{}", view.form_id),
        "取消",
        false,
        !disabled,
        move |_, window, cx| cancel(DockAction::QuestionCancel, window, cx),
    ));
    let submit = on_action.clone();
    buttons = buttons.child(action_button(
        theme,
        &format!("question-submit-{}", view.form_id),
        "提交回答",
        true,
        !disabled && view.complete,
        move |_, window, cx| submit(DockAction::QuestionSubmit, window, cx),
    ));
    frame.child(buttons).into_any_element()
}

fn custom_row<F>(
    theme: &Theme,
    view: &QuestionDockView<'_>,
    field: &QuestionFieldView<'_>,
    on_action: &F,
    input: QuestionInput<'_>,
) -> AnyElement
where
    F: Fn(DockAction, &mut Window, &mut App) + Clone + 'static,
{
    let on = view.custom_on;
    let tab = view.tab;
    let next_on = if field.multi { !on } else { true };
    let toggle_action = on_action.clone();
    let toggle_id = format!("question-custom-toggle-{}-{tab}", view.form_id);
    let mark = div()
        .id(toggle_id)
        .size(px(16.))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .rounded(if field.multi { px(4.) } else { px(999.) })
        .border_1()
        .border_color(if on {
            theme.colors.accent
        } else {
            theme.colors.hairline
        })
        .when(on, |el| {
            el.bg(theme.colors.accent)
                .child(Icon::NewCheck.view(11., theme.colors.on_accent))
        })
        .cursor_pointer()
        .on_click(move |_, window, cx| {
            toggle_action(
                DockAction::QuestionCustom {
                    field: tab,
                    on: next_on,
                },
                window,
                cx,
            );
        });
    let key_entity = input.entity.clone();
    let field_element = text_input(
        theme,
        &TextInputView {
            id: "question-custom-input",
            value: view.custom,
            placeholder: "输入你的答案……",
            focus: input.focus,
            masked: false,
            invalid: false,
            state: input.state,
        },
        input.entity,
        move |event, window, cx| {
            key_entity.update(cx, |screen, cx| {
                screen.question_custom_key(event, window, cx)
            })
        },
    );
    let click_action = on_action.clone();
    let field_slot = div()
        .id(format!("question-custom-field-{}-{tab}", view.form_id))
        .min_w(px(0.))
        .flex_1()
        .on_click(move |_, window, cx| {
            click_action(
                DockAction::QuestionCustom {
                    field: tab,
                    on: true,
                },
                window,
                cx,
            );
        })
        .child(field_element);
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .child(mark)
        .child(field_slot)
        .into_any_element()
}
