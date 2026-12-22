// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 输入区外壳与工具栏：整体布局、附件槽、模型选择器与提交按钮。

use gpui::{
    Anchor, AnchoredPositionMode, AnyElement, App, ClickEvent, CursorStyle, Div, IntoElement,
    MouseDownEvent, Stateful, Window, anchored, deferred, div, point, prelude::*, px,
};

use theme::{Theme, ui_rem};
use ui::icons::Icon;

/// 输入区整体外壳：底部居中限宽，包含 popover、卡片（附件/编辑器/工具栏）与状态行。
pub fn screen<P, A, E, T, S>(
    theme: &Theme,
    popover: Option<P>,
    attachment: Option<A>,
    editor: E,
    toolbar: T,
    status: S,
) -> Div
where
    P: IntoElement,
    A: IntoElement,
    E: IntoElement,
    T: IntoElement,
    S: IntoElement,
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
        // 零高锚点：浮层绝对定位在卡片上方 8px，向上增长，不参与布局计算。
        inner = inner.child(
            div().relative().w_full().h(px(0.)).child(
                deferred(
                    div()
                        .absolute()
                        .left(px(0.))
                        .right(px(0.))
                        .bottom(px(8.))
                        .child(popover),
                )
                .with_priority(1),
            ),
        );
    }

    div()
        .flex_shrink_0()
        .flex()
        .justify_center()
        .pb(px(2.))
        .child(inner.child(card).child(status))
}

/// 工具栏布局：左侧附件按钮与 agent 按钮，右侧模型选择与提交。
pub fn toolbar<A, G, M, S>(theme: &Theme, attach: A, agent: G, model: M, submit: S) -> Div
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
        .text_size(ui_rem(13.))
        .line_height(ui_rem(20.))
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
    pub provider_name: &'a str,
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
                    .text_size(ui_rem(12.))
                    .line_height(ui_rem(16.))
                    .text_color(theme.colors.text_muted)
                    .child(model.provider_name.to_owned()),
            )
            .child(
                div()
                    .text_size(ui_rem(13.))
                    .line_height(ui_rem(16.))
                    .text_color(theme.colors.icon_faint)
                    .child("/"),
            )
            .child(
                div()
                    .min_w(px(0.))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_size(ui_rem(13.))
                    .line_height(ui_rem(16.))
                    .text_color(theme.colors.text_secondary)
                    .child(model.name.to_owned()),
            ),
        None => div()
            .min_w(px(0.))
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .text_size(ui_rem(13.))
            .line_height(ui_rem(16.))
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

/// 模型按钮外层的布局容器；`panel` 存在时以按钮左下角为锚点向上弹出卡片。
pub fn model_wrapper(button: impl IntoElement, panel: Option<AnyElement>) -> Div {
    div()
        .relative()
        .flex()
        .flex_shrink_0()
        // 绝对定位的 anchored 在 flex 容器里按交叉轴居中计算静态位置，
        // 起点对齐才能让面板锚在按钮的左上角。
        .items_start()
        .child(button)
        .when_some(panel, |el, panel| {
            el.child(
                deferred(
                    anchored()
                        .anchor(Anchor::BottomLeft)
                        .offset(point(px(0.), px(-9.)))
                        .position_mode(AnchoredPositionMode::Local)
                        .snap_to_window_with_margin(px(8.))
                        .child(panel),
                )
                .with_priority(1),
            )
        })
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
        .when(!enabled, |el| {
            el.opacity(0.4).cursor(CursorStyle::OperationNotAllowed)
        })
        .on_click(on_click)
        .child(icon.view(16., theme.colors.brand_on))
}
