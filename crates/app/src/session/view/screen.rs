// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 会话页屏幕骨架：滚动时间线、回到底部按钮与请求停靠区。

use gpui::{
    AnyElement, App, ClickEvent, Div, ScrollHandle, Stateful, Window, div, prelude::*, px,
};

use theme::Theme;
use ui::icons::Icon;
use ui::widgets::edge_fade;

/// 会话页滚动视图数据。
pub struct ScreenView<'a> {
    pub scroll: &'a ScrollHandle,
    pub following: bool,
}

/// 渲染会话页骨架；时间线、选择层与停靠区由调用方作为元素传入。
pub fn render(
    theme: &Theme,
    view: &ScreenView<'_>,
    timeline: impl IntoElement,
    selection_layer: AnyElement,
    dock: Option<AnyElement>,
    on_follow: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Div {
    let scroller = div()
        .id("session-timeline-scroll")
        .flex_1()
        .min_h(px(0.))
        .w_full()
        .overflow_y_scroll()
        .track_scroll(view.scroll)
        .child(
            div().w_full().flex().justify_center().child(
                div()
                    .w_full()
                    .max_w(theme.layout.session_max_width)
                    .px(px(16.))
                    .pt(px(16.))
                    .pb(px(40.))
                    .child(timeline),
            ),
        );

    let jump_button = jump_to_bottom_button(theme, on_follow);
    let fade = px(20.);

    crate::shell::page::panel()
        .relative()
        // Windows 的视图标签位于面板头部内，非 Windows 需让出下溢的会话标题栏。
        .when(!cfg!(target_os = "windows"), |el| {
            el.pt(theme.layout.session_titlebar_overhang())
        })
        .child(
            div()
                .relative()
                .flex_1()
                .min_h(px(0.))
                .w_full()
                .flex()
                .flex_col()
                .overflow_hidden()
                .child(scroller)
                .child(div().absolute().inset_0().child(selection_layer))
                .child(
                    edge_fade(theme.colors.main_bg, true, fade)
                        .absolute()
                        .top(px(0.))
                        .left(px(0.)),
                )
                .child(
                    edge_fade(theme.colors.main_bg, false, fade)
                        .absolute()
                        .bottom(px(0.))
                        .left(px(0.)),
                )
                .when(!view.following, |el| {
                    el.child(
                        div()
                            .absolute()
                            .left(px(0.))
                            .right(px(0.))
                            .bottom(px(16.))
                            .flex()
                            .justify_center()
                            .child(jump_button),
                    )
                }),
        )
        .when_some(dock, |el, dock| el.child(dock))
}

/// 回到最底部按钮：28px 圆形图标按钮，悬浮在时间线底部、输入区上方。
fn jump_to_bottom_button(
    theme: &Theme,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    div()
        .id("session-jump-bottom")
        .size(px(28.))
        .rounded(px(999.))
        .flex()
        .items_center()
        .justify_center()
        .bg(theme.colors.contrast_bg)
        .text_color(theme.colors.contrast_fg)
        .shadow(theme.menu_shadow())
        .cursor_pointer()
        .hover(|style| style.opacity(0.9))
        .active(|style| style.opacity(0.8))
        .on_click(on_click)
        .child(Icon::ArrowDown.view(16., theme.colors.contrast_fg))
}
