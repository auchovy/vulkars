// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 网页搜索停靠卡片。

use gpui::{AnyElement, App, Window, div, prelude::*, px};

use theme::{Theme, ui_rem};

use super::DockAction;
use super::dock::{action_button, dock_frame, dock_header};

pub struct WebSearchDockView<'a> {
    pub description: Option<&'a str>,
    pub specific: bool,
    pub resolved: bool,
    /// 存在提供方字段时为 `Some`（即使选项为空也保留选项容器）。
    pub options: Option<Vec<WebSearchOptionView<'a>>>,
    pub sending: bool,
    pub connected: bool,
    pub error: bool,
    /// 提交通道尚未接入时的只读原因；存在时卡片全部按钮禁用并展示提示。
    pub unavailable: Option<&'a str>,
}

pub struct WebSearchOptionView<'a> {
    pub value: &'a str,
    pub label: &'a str,
    pub selected: bool,
}

pub(super) fn render_dock<F>(
    theme: &Theme,
    view: &WebSearchDockView<'_>,
    on_action: &F,
) -> AnyElement
where
    F: Fn(DockAction, &mut Window, &mut App) + Clone + 'static,
{
    let specific = view.specific;
    let disabled = view.unavailable.is_some();
    let mut frame = dock_frame(theme);
    let description = view.description.unwrap_or(if specific {
        "选择本次网页搜索使用的提供方。"
    } else {
        "允许本次会话使用网页搜索吗？"
    });
    frame = frame.child(dock_header(theme, "网页搜索", Some(description)));
    if let Some(reason) = view.unavailable {
        frame = frame.child(
            div()
                .text_size(ui_rem(12.))
                .line_height(ui_rem(18.))
                .text_color(theme.colors.text_muted)
                .child(reason.to_owned()),
        );
    }

    if let Some(options) = view.options.as_deref() {
        let options = options
            .iter()
            .enumerate()
            .map(|(index, option)| {
                let on_action = on_action.clone();
                let value = option.value.to_owned();
                action_button(
                    theme,
                    &format!("websearch-option-{}", index),
                    option.label,
                    option.selected,
                    !view.sending && !disabled,
                    move |_, window, cx| {
                        on_action(DockAction::WebSearchSelect(value.clone()), window, cx);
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

    if view.error {
        frame = frame.child(
            div()
                .text_size(ui_rem(12.))
                .text_color(theme.colors.text_base)
                .child("提交失败，请重试。"),
        );
    }

    let allow_enabled =
        !view.sending && view.connected && (!specific || view.resolved) && !disabled;
    let label = if view.sending {
        "提交中…"
    } else if specific {
        "确认提供方"
    } else {
        "允许"
    };
    let submit = on_action.clone();
    let mut buttons = div().flex().items_center().gap(px(8.)).child(action_button(
        theme,
        "websearch-submit",
        label,
        true,
        allow_enabled,
        move |_, window, cx| {
            submit(DockAction::WebSearchSubmit { disable: false }, window, cx);
        },
    ));
    if !specific {
        let disable = on_action.clone();
        buttons = buttons.child(action_button(
            theme,
            "websearch-disable",
            "禁用",
            false,
            !view.sending && view.connected && !disabled,
            move |_, window, cx| {
                disable(DockAction::WebSearchSubmit { disable: true }, window, cx);
            },
        ));
    }
    frame.child(buttons).into_any_element()
}
