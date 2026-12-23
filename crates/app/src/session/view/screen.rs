// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 会话页屏幕骨架：虚拟化时间线、回到底部按钮与请求停靠区。

use gpui::{AnyElement, App, ClickEvent, Div, Stateful, Window, div, prelude::*, px};

use theme::Theme;
use ui::icons::Icon;
use ui::widgets::edge_fade;

/// 会话页滚动视图数据。
pub struct ScreenView {
    pub following: bool,
}

/// 渲染会话页骨架；虚拟列表自身负责滚动与视口测量。
pub fn render(
    theme: &Theme,
    view: &ScreenView,
    timeline: AnyElement,
    selection_layer: AnyElement,
    queue: Option<AnyElement>,
    dock: Option<AnyElement>,
    scrollbar: AnyElement,
    on_follow: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Div {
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
                .child(timeline)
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
                .child(scrollbar)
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
        .when_some(queue, |el, queue| el.child(queue))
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
