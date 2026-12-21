// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 侧面板检查项列表视觉。

use gpui::{Div, Rgba, div, prelude::*, px};

use crate::theme::Theme;

/// 检查项的借用视图。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CheckItemView<'a> {
    pub label: &'a str,
    pub status: CheckStatusView,
}

/// 检查项状态，只负责颜色与标签映射。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckStatusView {
    Passed,
    Failed,
    Pending,
}

impl CheckStatusView {
    pub fn label(self) -> &'static str {
        match self {
            Self::Passed => "通过",
            Self::Failed => "失败",
            Self::Pending => "待检查",
        }
    }

    fn dot_color(self, theme: &Theme) -> Rgba {
        match self {
            Self::Passed => theme.colors.success,
            Self::Failed => theme.colors.danger,
            Self::Pending => theme.colors.text_muted,
        }
    }

    fn status_color(self, theme: &Theme) -> Rgba {
        match self {
            Self::Passed => theme.colors.text_secondary,
            Self::Failed => theme.colors.danger,
            Self::Pending => theme.colors.text_muted,
        }
    }
}

pub(super) fn render_checks(theme: &Theme, items: &[CheckItemView<'_>]) -> Div {
    if items.is_empty() {
        return super::empty_hint(theme, "还没有检查结果。");
    }
    div()
        .flex()
        .flex_col()
        .gap(px(4.))
        .children(items.iter().map(|item| check_row(theme, item)))
}

fn check_row(theme: &Theme, item: &CheckItemView<'_>) -> Div {
    div()
        .h(theme.layout.sidebar_row_height)
        .flex()
        .items_center()
        .gap(px(8.))
        .px(px(8.))
        .rounded(theme.layout.radius_row)
        .text_size(px(13.))
        .line_height(px(20.))
        .text_color(theme.colors.text_row)
        .child(
            div()
                .size(px(6.))
                .flex_shrink_0()
                .rounded_full()
                .bg(item.status.dot_color(theme)),
        )
        .child(
            div()
                .min_w(px(0.))
                .flex_1()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(item.label.to_owned()),
        )
        .child(
            div()
                .flex_shrink_0()
                .text_size(px(11.))
                .line_height(px(16.))
                .text_color(item.status.status_color(theme))
                .child(item.status.label()),
        )
}
