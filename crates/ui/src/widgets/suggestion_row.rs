// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use gpui::{
    App, ClickEvent, Div, ElementId, Rgba, SharedString, Stateful, Window, div, prelude::*,
    px,
};

use theme::Theme;

/// 命令面板建议行：30px 最小高度、左右内边距 8px、圆角 8px、13px 正文，
/// 左侧 18px 字形槽 + 可截断的标题与 11px 弱化描述；选中行用抬升底色。
#[allow(clippy::too_many_arguments)]
pub fn suggestion_row(
    theme: &Theme,
    id: impl Into<ElementId>,
    glyph: &'static str,
    glyph_color: Rgba,
    label: impl Into<SharedString>,
    description: impl Into<SharedString>,
    selected: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let description: SharedString = description.into();
    let row = div()
        .id(id)
        .min_h(px(30.))
        .px(px(8.))
        .py(px(4.))
        .flex()
        .items_center()
        .gap(px(8.))
        .rounded(px(8.))
        .text_size(px(13.))
        .line_height(px(20.))
        .text_color(theme.colors.text_base)
        .when(selected, |el| el.bg(theme.colors.raised_bg))
        .when(!selected, |el| {
            el.hover(|style| style.bg(theme.colors.menu_item_hover))
        })
        .on_click(on_click)
        .child(
            div()
                .flex_shrink_0()
                .w(px(18.))
                .flex()
                .justify_center()
                .text_size(px(12.))
                .text_color(glyph_color)
                .child(glyph),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .flex()
                .flex_col()
                .child(div().truncate().child(label.into()))
                .when(!description.is_empty(), |el| {
                    el.child(
                        div()
                            .truncate()
                            .text_size(px(11.))
                            .line_height(px(16.))
                            .text_color(theme.colors.text_muted)
                            .child(description),
                    )
                }),
        );

    row
}
