// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 设置页通用布局：通栏分隔线与行式设置项。

use gpui::{Div, FontWeight, SharedString, div, prelude::*, px};

use theme::{Theme, ui_rem};
use ui::widgets::hairline;

/// 通栏细分隔线，作为设置行之间的分隔。
pub fn divider(theme: &Theme) -> Div {
    div().w_full().child(hairline(theme.colors.hairline))
}

/// 分组标题：小号次级文字，与设置行文字左缘对齐。
pub fn group_title(theme: &Theme, title: impl Into<SharedString>) -> Div {
    div()
        .h(px(32.))
        .flex()
        .items_center()
        .text_size(ui_rem(12.))
        .line_height(ui_rem(18.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme.colors.text_secondary)
        .child(title.into())
}

/// 设置行：左侧标题与说明，右侧控件由调用方追加。
pub fn setting_row(
    theme: &Theme,
    title: impl Into<SharedString>,
    description: impl Into<SharedString>,
) -> Div {
    let title = title.into();
    let description = description.into();
    div()
        .w_full()
        .py(px(14.))
        .min_h(px(60.))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(16.))
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(
                    div()
                        .text_size(ui_rem(13.))
                        .line_height(ui_rem(20.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.colors.text_base)
                        .child(title),
                )
                .when(!description.is_empty(), |el| {
                    el.child(
                        div()
                            .text_size(ui_rem(12.))
                            .line_height(ui_rem(18.))
                            .text_color(theme.colors.text_secondary)
                            .child(description),
                    )
                }),
        )
}
