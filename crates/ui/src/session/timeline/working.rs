// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 时间线底部的工作步骤与重试提示。

use gpui::{AnyElement, div, prelude::*, px};

use crate::theme::Theme;
use crate::widgets;

pub struct WorkingStepView<'a> {
    pub kind_label: &'static str,
    pub label: Option<&'a str>,
    pub detail: Option<&'a str>,
    pub path: Option<&'a str>,
    pub file: Option<&'a str>,
    pub extra_files: usize,
    pub running: bool,
}

pub struct RetryView<'a> {
    pub attempt: u32,
    pub message: &'a str,
}

pub(super) fn working_step_row(theme: &Theme, step: &WorkingStepView<'_>) -> AnyElement {
    let label = step
        .label
        .filter(|label| !label.is_empty())
        .unwrap_or(step.kind_label);
    let mut row = div().flex().items_center().gap(px(8.));
    if step.running {
        row = row.child(widgets::spinner(theme));
    }
    row = row.child(
        div()
            .text_size(px(13.))
            .line_height(px(20.))
            .text_color(theme.colors.text_secondary)
            .child(label.to_owned()),
    );
    if let Some(detail) = step
        .detail
        .map(str::trim)
        .filter(|detail| !detail.is_empty())
    {
        row = row.child(
            div()
                .text_size(px(12.))
                .line_height(px(18.))
                .text_color(theme.colors.text_muted)
                .child(detail.to_owned()),
        );
    }
    if let Some(path) = step.path.or(step.file) {
        row = row.child(widgets::badge(theme, path, widgets::BadgeVariant::Subtle));
    }
    if step.extra_files > 0 {
        row = row.child(widgets::badge(
            theme,
            format!("+{}", step.extra_files),
            widgets::BadgeVariant::Subtle,
        ));
    }
    row.into_any_element()
}

pub(super) fn retry_row(theme: &Theme, retry: &RetryView<'_>) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .child(widgets::badge(theme, "重试", widgets::BadgeVariant::Subtle))
        .child(
            div()
                .text_size(px(12.))
                .line_height(px(18.))
                .text_color(theme.colors.text_secondary)
                .child(format!("第 {} 次重试：{}", retry.attempt, retry.message)),
        )
        .into_any_element()
}
