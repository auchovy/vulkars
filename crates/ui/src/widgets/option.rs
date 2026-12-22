// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use gpui::{
    AnyElement, App, BoxShadow, ClickEvent, Div, ElementId, FontWeight, Rgba, SharedString,
    Stateful, Window, div, prelude::*, px,
};

use theme::{Theme, ui_rem};

use crate::icons::Icon;

fn inset_hairline(color: Rgba) -> BoxShadow {
    BoxShadow::new(px(0.), px(0.), color.into())
        .spread_radius(px(0.5))
        .inset()
}

/// 单行选择项：13px 标题、11px 副标题与选中勾号。
pub fn option_row(
    theme: &Theme,
    id: impl Into<ElementId>,
    title: impl Into<SharedString>,
    subtitle: impl Into<SharedString>,
    active: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let row = div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(10.))
        .p(px(8.))
        .px(px(12.))
        .rounded(px(8.))
        .hover(|style| style.bg(theme.colors.hover_bg))
        .on_click(on_click);
    let row = if active {
        row.bg(theme.colors.active_bg)
            .shadow(vec![inset_hairline(theme.colors.border_strong)])
    } else {
        row.shadow(vec![inset_hairline(theme.colors.border_muted)])
    };
    row.child(
        div()
            .text_size(ui_rem(13.))
            .line_height(ui_rem(18.))
            .font_weight(if active {
                FontWeight::MEDIUM
            } else {
                FontWeight::NORMAL
            })
            .text_color(theme.colors.text_base)
            .child(title.into()),
    )
    .child(
        div()
            .flex_1()
            .min_w(px(0.))
            .truncate()
            .text_size(ui_rem(11.))
            .line_height(ui_rem(16.))
            .text_color(theme.colors.text_muted)
            .child(subtitle.into()),
    )
    .when(active, |el| {
        el.child(Icon::NewCheck.view(14., theme.colors.text_base))
    })
}

/// 卡片式选择项：13px 标题与 11px 说明。
pub fn option_card(
    theme: &Theme,
    id: impl Into<ElementId>,
    title: impl Into<SharedString>,
    description: impl Into<SharedString>,
    active: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let card = div()
        .id(id)
        .flex()
        .flex_col()
        .gap(px(2.))
        .p(px(12.))
        .rounded(px(8.))
        .hover(|style| style.bg(theme.colors.hover_bg))
        .on_click(on_click);
    let card = if active {
        card.bg(theme.colors.active_bg)
            .shadow(vec![inset_hairline(theme.colors.border_strong)])
    } else {
        card.shadow(vec![inset_hairline(theme.colors.border_muted)])
    };
    card.child(
        div()
            .text_size(ui_rem(13.))
            .line_height(ui_rem(18.))
            .font_weight(if active {
                FontWeight::MEDIUM
            } else {
                FontWeight::NORMAL
            })
            .text_color(theme.colors.text_base)
            .child(title.into()),
    )
    .child(
        div()
            .text_size(ui_rem(11.))
            .line_height(ui_rem(16.))
            .text_color(theme.colors.text_muted)
            .child(description.into()),
    )
}

/// 大块选择卡片：图标在上、标签在下，整卡等宽可点击；选中态使用高亮底色与描边。
pub fn choice_card(
    theme: &Theme,
    id: impl Into<ElementId>,
    icon: Icon,
    label: impl Into<SharedString>,
    selected: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let colors = theme.colors;
    let fg = if selected {
        colors.text_base
    } else {
        colors.text_secondary
    };
    let card = div()
        .id(id)
        .flex()
        .flex_1()
        .min_w(px(0.))
        .h(px(96.))
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(8.))
        .rounded(px(12.))
        .border_1()
        .cursor_pointer()
        .text_size(ui_rem(12.))
        .line_height(ui_rem(18.))
        .font_weight(if selected {
            FontWeight::MEDIUM
        } else {
            FontWeight::NORMAL
        })
        .text_color(fg)
        .child(icon.view(20., fg))
        .child(label.into());

    let card = if selected {
        card.bg(colors.active_bg).border_color(colors.border_strong)
    } else {
        card.bg(colors.raised_bg)
            .border_color(colors.border_muted)
            .hover(move |style| style.bg(colors.hover_bg))
    };
    card.on_click(on_click)
}

/// 选项胶囊组容器：浅色底、0.5px 描边、4px 间距。
pub fn chip_group(theme: &Theme, children: Vec<AnyElement>) -> Div {
    div()
        .flex()
        .flex_wrap()
        .gap(px(4.))
        .p(px(4.))
        .rounded(px(8.))
        .bg(theme.colors.raised_bg)
        .shadow(vec![inset_hairline(theme.colors.border_muted)])
        .children(children)
}

/// 单选胶囊：高 28px、12px 文字，选中时使用 layer-03 底色。
pub fn chip(
    theme: &Theme,
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    selected: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    div()
        .id(id)
        .h(px(28.))
        .px(px(12.))
        .flex()
        .items_center()
        .rounded(px(8.))
        .text_size(ui_rem(12.))
        .line_height(ui_rem(18.))
        .cursor_pointer()
        .when(selected, |el| {
            el.bg(theme.colors.active_bg)
                .text_color(theme.colors.text_base)
        })
        .when(!selected, |el| {
            el.text_color(theme.colors.text_secondary)
                .hover(|style| style.bg(theme.colors.hover_bg))
        })
        .on_click(on_click)
        .child(label.into())
}
