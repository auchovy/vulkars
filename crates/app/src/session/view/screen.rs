// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 会话页屏幕骨架：滚动时间线、回到底部按钮与请求停靠区。

use gpui::{AnyElement, App, ClickEvent, Div, ScrollHandle, Window, div, prelude::*, px};

use theme::Theme;
use ui::widgets;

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

    let jump_button = widgets::button(
        theme,
        "session-jump-bottom",
        "回到底部",
        widgets::ButtonVariant::Secondary,
        false,
        on_follow,
    );

    crate::shell::page::panel()
        .relative()
        // Windows 的视图标签位于面板头部内，非 Windows 仍为标题栏下溢预留 26px。
        .when(!cfg!(target_os = "windows"), |el| {
            el.pt(theme.layout.titlebar_views_height)
        })
        .child(
            div()
                .relative()
                .flex_1()
                .min_h(px(0.))
                .w_full()
                .flex()
                .flex_col()
                .child(scroller)
                .child(div().absolute().inset_0().child(selection_layer))
                .when(!view.following, |el| {
                    el.child(
                        div()
                            .absolute()
                            .left(px(0.))
                            .right(px(0.))
                            .bottom(px(12.))
                            .flex()
                            .justify_center()
                            .child(jump_button),
                    )
                }),
        )
        .when_some(dock, |el, dock| el.child(dock))
}
