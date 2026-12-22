// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 停靠卡片共用的外观与按钮控件。

use gpui::{
    App, ClickEvent, Div, FontWeight, SharedString, Stateful, Window, div, prelude::*, px, relative,
};

use theme::{Theme, ui_rem};

/// 权限答复选项，由调用方映射到协议层答复类型。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PermissionReplyView {
    Once,
    Always,
    Reject,
}

pub(super) fn dock_frame(theme: &Theme) -> Div {
    div()
        .w_full()
        .max_w(theme.layout.conversation_max_width)
        .flex()
        .flex_col()
        .gap(px(10.))
        .p(px(12.))
        .rounded(theme.layout.menu_radius)
        .border_1()
        .border_color(theme.colors.hairline)
        .bg(theme.colors.raised_bg)
}

pub(super) fn dock_header(theme: &Theme, title: &str, subtitle: Option<&str>) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(4.))
        .child(
            div()
                .text_size(ui_rem(13.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.colors.text_base)
                .child(title.to_owned()),
        )
        .when_some(subtitle, |el, text| {
            el.child(
                div()
                    .text_size(ui_rem(12.))
                    .line_height(relative(1.5))
                    .text_color(theme.colors.text_secondary)
                    .child(text.to_owned()),
            )
        })
}

pub(super) fn action_button(
    theme: &Theme,
    id: &str,
    label: impl Into<SharedString>,
    primary: bool,
    enabled: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let label: SharedString = label.into();
    div()
        .id(id.to_owned())
        .flex()
        .items_center()
        .justify_center()
        .h(theme.layout.menu_item_height)
        .px(theme.layout.menu_item_padding)
        .rounded(theme.layout.menu_item_radius)
        .border_1()
        .border_color(theme.colors.hairline)
        .when(primary, |el| el.bg(theme.colors.active_bg))
        .when(!primary, |el| el.bg(theme.colors.main_bg))
        .text_size(ui_rem(12.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(if primary {
            theme.colors.text_base
        } else {
            theme.colors.text_secondary
        })
        .when(enabled, move |el| {
            el.cursor_pointer()
                .hover(|style| style.bg(theme.colors.hover_bg))
                .on_click(on_click)
        })
        .when(!enabled, |el| el.opacity(0.45))
        .child(label)
}
