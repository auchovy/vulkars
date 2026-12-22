// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 问题表单停靠卡片。

use gpui::{AnyElement, App, FontWeight, Window, div, prelude::*, px};

use theme::{Theme, ui_rem};

use super::DockAction;
use super::dock::{action_button, dock_frame, dock_header};

pub struct QuestionDockView<'a> {
    pub form_id: &'a str,
    pub session_id: &'a str,
    pub title: &'a str,
    pub total: usize,
    pub tab: usize,
    pub field: Option<QuestionFieldView<'a>>,
    pub custom: Option<&'a str>,
    pub complete: bool,
    /// 提交通道尚未接入时的只读原因；存在时卡片全部按钮禁用并展示提示。
    pub unavailable: Option<&'a str>,
}

pub struct QuestionFieldView<'a> {
    pub label: &'a str,
    pub required: bool,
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
    }
    if let Some(custom) = view.custom {
        frame = frame.child(
            div()
                .text_size(ui_rem(12.))
                .text_color(theme.colors.text_secondary)
                .child(format!("自定义：{custom}")),
        );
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
