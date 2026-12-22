// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use gpui::{
    AnyElement, App, ClickEvent, Div, ElementId, SharedString, Stateful, Window, div, prelude::*,
    px,
};

use theme::{Theme, ui_rem};

/// 命令面板建议行：单行 30px 高、左右内边距 8px、圆角 8px、13px 正文，
/// 左侧可选 16px 图标，标题与 12px 弱化描述同行；选中行用按下态底色。
pub fn suggestion_row(
    theme: &Theme,
    id: impl Into<ElementId>,
    icon: Option<AnyElement>,
    label: impl Into<SharedString>,
    description: impl Into<SharedString>,
    selected: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let description: SharedString = description.into();
    div()
        .id(id)
        .w_full()
        .h(px(30.))
        .flex_shrink_0()
        .px(px(8.))
        .flex()
        .items_center()
        .gap(px(8.))
        .rounded(theme.layout.menu_item_radius)
        .text_size(ui_rem(13.))
        .line_height(ui_rem(20.))
        .text_color(theme.colors.text_base)
        .when(selected, |el| el.bg(theme.colors.overlay_pressed))
        .when(!selected, |el| {
            el.hover(|style| style.bg(theme.colors.menu_item_hover))
        })
        .on_click(on_click)
        .when_some(icon, |el, icon| el.child(icon))
        .child(
            div()
                .flex()
                .flex_1()
                .min_w(px(0.))
                .items_center()
                .gap(px(8.))
                .child(div().min_w(px(0.)).truncate().child(label.into()))
                .when(!description.is_empty(), |el| {
                    el.child(
                        div()
                            .min_w(px(0.))
                            .flex_1()
                            .truncate()
                            .text_size(ui_rem(12.))
                            .line_height(ui_rem(16.))
                            .text_color(theme.colors.text_muted)
                            .child(description),
                    )
                }),
        )
}
