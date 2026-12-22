// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! MCP 征询停靠卡片。

use gpui::{AnyElement, div, prelude::*};

use theme::{Theme, ui_rem};

use super::dock::{dock_frame, dock_header};

pub struct ElicitationDockView<'a> {
    pub title: &'a str,
    pub description: Option<&'a str>,
    pub fields: Vec<ElicitationFieldView<'a>>,
}

pub struct ElicitationFieldView<'a> {
    pub label: &'a str,
    pub required: bool,
}

pub(super) fn render_dock(theme: &Theme, view: &ElicitationDockView<'_>) -> AnyElement {
    let mut frame = dock_frame(theme);
    frame = frame.child(dock_header(
        theme,
        view.title,
        Some(view.description.unwrap_or("MCP 工具请求确认。")),
    ));
    for field in &view.fields {
        frame = frame.child(
            div()
                .text_size(ui_rem(12.))
                .text_color(theme.colors.text_secondary)
                .child(format!(
                    "{}{}",
                    field.label,
                    if field.required { " *" } else { "" }
                )),
        );
    }
    frame = frame.child(
        div()
            .text_size(ui_rem(12.))
            .text_color(theme.colors.text_muted)
            .child("MCP 征询表单交互待 runtime 接入。"),
    );
    frame.into_any_element()
}
