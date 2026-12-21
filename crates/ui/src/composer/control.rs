// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 输入区外壳与工具栏：整体布局、附件槽、模型选择器与提交按钮。

use gpui::{
    App, ClickEvent, Div, IntoElement, MouseDownEvent, Stateful, Window, div, prelude::*, px,
};

use crate::icons::Icon;
use crate::theme::Theme;
use crate::widgets;

/// 输入区整体外壳：底部居中限宽，包含 popover、卡片（附件/编辑器/工具栏）与状态行。
pub fn screen<P, A, E, T>(
    theme: &Theme,
    popover: Option<P>,
    attachment: Option<A>,
    editor: E,
    toolbar: T,
) -> Div
where
    P: IntoElement,
    A: IntoElement,
    E: IntoElement,
    T: IntoElement,
{
    let mut card = div()
        .w_full()
        .flex()
        .flex_col()
        .rounded(theme.layout.radius_composer)
        .bg(theme.colors.raised_bg)
        .shadow(theme.composer_shadow());
    if let Some(attachment) = attachment {
        card = card.child(div().px(px(18.)).pt(px(16.)).child(attachment));
    }
    let card = card.child(editor).child(toolbar);

    let mut inner = div()
        .w_full()
        .max_w(theme.layout.session_max_width)
        .px(px(16.))
        .flex()
        .flex_col();
    if let Some(popover) = popover {
        inner = inner.child(div().mb(px(8.)).child(popover));
    }

    div()
        .flex_shrink_0()
        .flex()
        .justify_center()
        .pb(px(2.))
        .child(inner.child(card).child(status_row(theme)))
}

/// 卡片下方的固定高度状态行。
fn status_row(theme: &Theme) -> Div {
    // Electron 在卡片下方固定留出 2px + 24px，即使还没有统计数据也占位，保证输入区底边高度一致。
    div()
        .mt(px(2.))
        .h(px(24.))
        .w_full()
        .flex()
        .items_center()
        .justify_center()
        .gap(px(8.))
        .overflow_hidden()
        .text_size(px(12.))
        .line_height(px(18.))
        .text_color(theme.colors.text_muted)
}

/// 工具栏布局：左侧附件按钮与 agent 按钮，右侧模型选择与提交。
pub fn toolbar<A, G, M, S>(
    theme: &Theme,
    attach: A,
    agent: G,
    model: M,
    submit: S,
) -> Div
where
    A: IntoElement,
    G: IntoElement,
    M: IntoElement,
    S: IntoElement,
{
    div()
        .h(theme.layout.composer_toolbar_height)
        .flex_shrink_0()
        .flex()
        .items_center()
        .px(px(13.))
        .pb(px(2.))
        .child(attach)
        .child(
            div()
                .ml(px(4.))
                .mr(px(12.))
                .h_full()
                .min_w(px(0.))
                .flex_1()
                .flex()
                .items_center()
                .gap(px(2.))
                .overflow_hidden()
                .child(agent),
        )
        .child(
            div()
                .flex_shrink_0()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(model)
                .child(submit),
        )
}

/// 附件按钮：圆形悬浮按钮。
pub fn attach_button(
    theme: &Theme,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    div()
        .id("composer-attach")
        .size(px(28.))
        .flex_shrink_0()
        .rounded(px(8.))
        .flex()
        .items_center()
        .justify_center()
        .text_color(theme.colors.brand_logo)
        .cursor_pointer()
        .hover(|style| style.bg(theme.colors.hover_bg))
        .on_click(on_click)
        .child(Icon::NewPlus.view(16., theme.colors.brand_logo))
}

/// agent 切换按钮：显示当前 agent 名称。
pub fn agent_button(
    theme: &Theme,
    label: &str,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    div()
        .id("composer-control-agent")
        .h(px(28.))
        .px(px(12.))
        .flex()
        .items_center()
        .gap(px(6.))
        .rounded(px(8.))
        .text_size(px(13.))
        .line_height(px(20.))
        .text_color(theme.colors.text_secondary)
        .cursor_pointer()
        .hover(|style| style.bg(theme.colors.hover_bg))
        .on_click(on_click)
        .child(
            div()
                .min_w(px(0.))
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(label.to_owned()),
        )
}

/// 模型按钮中展示的模型标识。
pub struct ModelLabel<'a> {
    pub provider_id: &'a str,
    pub name: &'a str,
}

/// 模型按钮；`model` 为 `None` 时显示占位文字。
pub fn model_button(
    theme: &Theme,
    model: Option<ModelLabel<'_>>,
    open: bool,
    on_mouse_down: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let label = match model {
        Some(model) => div()
            .min_w(px(0.))
            .flex()
            .items_center()
            .gap(px(6.))
            .child(
                div()
                    .min_w(px(0.))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_size(px(12.))
                    .line_height(px(16.))
                    .text_color(theme.colors.text_muted)
                    .child(model.provider_id.to_owned()),
            )
            .child(
                div()
                    .text_size(px(13.))
                    .line_height(px(16.))
                    .text_color(theme.colors.icon_faint)
                    .child("/"),
            )
            .child(
                div()
                    .min_w(px(0.))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_size(px(13.))
                    .line_height(px(16.))
                    .text_color(theme.colors.text_secondary)
                    .child(model.name.to_owned()),
            ),
        None => div()
            .min_w(px(0.))
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .text_size(px(13.))
            .line_height(px(16.))
            .text_color(theme.colors.text_muted)
            .child("选择模型"),
    };

    div()
        .id("composer-control-model")
        .h(px(28.))
        .max_w(px(260.))
        .px(px(12.))
        .flex()
        .items_center()
        .gap(px(6.))
        .rounded(px(8.))
        .cursor_pointer()
        .when(open, |el| el.bg(theme.colors.active_bg))
        .when(!open, |el| {
            el.hover(|style| style.bg(theme.colors.hover_bg))
        })
        .capture_any_mouse_down(on_mouse_down)
        .child(label)
        // 与 Electron 的 -ml-0.5 -mr-1 一致：箭头贴近模型名，右侧留 8px。
        .child(
            div()
                .flex_shrink_0()
                .ml(px(-2.))
                .mr(px(-4.))
                .child(Icon::NewChevronDown.view(16., theme.colors.text_muted)),
        )
}

/// 模型按钮外层的相对定位容器，用于悬挂下拉面板。
pub fn model_wrapper(button: impl IntoElement, picker: Option<Stateful<Div>>) -> Div {
    div()
        .relative()
        .flex_shrink_0()
        .child(button)
        .when_some(picker, |el, picker| el.child(picker))
}

/// 模型下拉中的一行。
pub fn model_row(
    theme: &Theme,
    key: gpui::SharedString,
    display_name: &str,
    provider_id: &str,
    selected: bool,
    active: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    div()
        .id(key)
        .h(theme.layout.menu_item_height)
        .px(theme.layout.menu_item_padding)
        .flex()
        .items_center()
        .gap(px(8.))
        .rounded(theme.layout.menu_item_radius)
        .text_size(px(13.))
        .line_height(px(20.))
        .cursor_pointer()
        .when(selected, |el| el.bg(theme.colors.raised_bg))
        .when(active && !selected, |el| el.bg(theme.colors.menu_item_hover))
        .when(!selected && !active, |el| {
            el.hover(|style| style.bg(theme.colors.menu_item_hover))
        })
        .on_click(on_click)
        .child(
            div()
                .min_w(px(0.))
                .flex_1()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_color(theme.colors.text_base)
                .child(display_name.to_owned()),
        )
        .child(
            div()
                .min_w(px(0.))
                .max_w(px(110.))
                .flex_shrink_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_size(px(11.))
                .line_height(px(16.))
                .text_color(theme.colors.text_muted)
                .child(provider_id.to_owned()),
        )
        .when(selected, |el| {
            el.child(
                div()
                    .flex_shrink_0()
                    .child(Icon::NewCheck.view(14., theme.colors.text_secondary)),
            )
        })
}

/// 模型下拉面板；没有可用模型时显示 `empty_label`。
pub fn model_picker(
    theme: &Theme,
    rows: Vec<Stateful<Div>>,
    count: usize,
    empty_label: &str,
    on_out: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let body = div()
        .id("composer-model-body")
        .when(rows.is_empty(), |el| {
            el.px(px(8.))
                .py(px(10.))
                .text_size(px(13.))
                .line_height(px(20.))
                .text_color(theme.colors.text_muted)
                .child(empty_label.to_owned())
        })
        .when(!rows.is_empty(), |el| {
            el.flex()
                .flex_col()
                .gap(px(2.))
                .max_h(px(280.))
                .overflow_y_scroll()
                .children(rows)
        });

    widgets::popover(theme)
        .id("composer-model-panel")
        .w(px(300.))
        .on_mouse_down_out(on_out)
        .child(
            div()
                .h(px(24.))
                .px(px(8.))
                .flex()
                .items_center()
                .justify_between()
                .text_size(px(11.))
                .line_height(px(16.))
                .text_color(theme.colors.text_muted)
                .child("选择模型")
                .when(count > 0, |el| el.child(format!("{count} 项"))),
        )
        .child(body)
}

/// 提交/停止按钮：圆形图标按钮。
pub fn submit_button(
    theme: &Theme,
    stopping: bool,
    enabled: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let icon = if stopping {
        Icon::Stop
    } else {
        Icon::NewArrowUp
    };

    div()
        .id("composer-submit")
        .size(px(28.))
        .flex_shrink_0()
        .rounded(px(999.))
        .flex()
        .items_center()
        .justify_center()
        .bg(theme.colors.brand_logo)
        .text_color(theme.colors.brand_on)
        .when(enabled, |el| el.cursor_pointer())
        .when(!enabled, |el| el.opacity(0.4))
        .on_click(on_click)
        .child(icon.view(16., theme.colors.brand_on))
}
