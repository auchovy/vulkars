// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 根壳层布局：标题栏、左侧栏、主区域、底部终端停靠与顶部连接横幅。

use gpui::{Div, Pixels, div, prelude::*, px};

use crate::theme::Theme;

/// 壳层顶部提示条。
pub struct ShellBanner<'a> {
    pub text: &'a str,
    /// 错误或断线使用强调色，连接中使用次级文字色。
    pub accent: bool,
}

/// 根壳层视图数据。
pub struct ShellView<'a> {
    pub terminal_height: Pixels,
    pub banner: Option<ShellBanner<'a>>,
}

/// 渲染根壳层；标题栏、主内容与终端内容由调用方以元素传入，`sidebar` 与
/// `side_panel` 为可折叠的左右侧栏，`footer` 为贴在主内容下方的输入区，
/// `overlay` 为覆盖整窗的弹窗层（如设置弹窗）。
pub fn render(
    theme: &Theme,
    view: &ShellView<'_>,
    titlebar: impl IntoElement,
    sidebar: Option<impl IntoElement>,
    main: impl IntoElement,
    side_panel: Option<impl IntoElement>,
    footer: Option<impl IntoElement>,
    overlay: Option<impl IntoElement>,
    terminal: Option<impl IntoElement>,
) -> Div {
    let content = if let Some(footer) = footer {
        div()
            .flex_1()
            .min_h(px(0.))
            .w_full()
            .flex()
            .flex_col()
            .child(div().flex_1().min_h(px(0.)).w_full().child(main))
            .child(footer)
    } else {
        div().flex_1().min_h(px(0.)).w_full().child(main)
    };
    let windows = cfg!(target_os = "windows");
    div()
        .relative()
        .size_full()
        .flex()
        .flex_col()
        // Windows 下窗口底色是导航表面，工作区面板以左上圆角叠在其上。
        .bg(if windows {
            theme.colors.sidebar_bg
        } else {
            theme.colors.main_bg
        })
        .text_color(theme.colors.text_base)
        .child(titlebar)
        .child(
            div()
                .flex_1()
                .min_h(px(0.))
                .flex()
                .flex_row()
                .when_some(sidebar, |el, sidebar| el.child(sidebar))
                .child(
                    div()
                        .relative()
                        .flex_1()
                        .min_w(px(0.))
                        .h_full()
                        .flex()
                        .flex_col()
                        .when(windows, |el| {
                            el.bg(theme.colors.main_bg)
                                .rounded_tl(theme.layout.radius_card)
                                .overflow_hidden()
                        })
                        .child(content)
                        .when_some(terminal, |el, terminal| {
                            el.child(
                                div()
                                    .h(view.terminal_height)
                                    .w_full()
                                    .flex_shrink_0()
                                    .border_t_1()
                                    .border_color(theme.colors.hairline)
                                    .overflow_hidden()
                                    .child(terminal),
                            )
                        })
                        .when_some(view.banner.as_ref(), |el, banner| {
                            el.child(
                                div()
                                    .absolute()
                                    .top(px(8.))
                                    .left(px(0.))
                                    .right(px(0.))
                                    .flex()
                                    .justify_center()
                                    .child(
                                        div()
                                            .px_3()
                                            .py_1()
                                            .rounded(px(8.))
                                            .bg(theme.colors.raised_bg)
                                            .text_size(px(12.))
                                            .line_height(px(16.))
                                            .text_color(if banner.accent {
                                                theme.colors.accent
                                            } else {
                                                theme.colors.text_secondary
                                            })
                                            .child(banner.text.to_owned()),
                                    ),
                            )
                        }),
                )
                .when_some(side_panel, |el, side_panel| el.child(side_panel)),
        )
        .when_some(overlay, |el, overlay| {
            el.child(
                div()
                    // Windows 全窗层从标题栏下方开始，避免盖住右上角的系统窗口按钮。
                    .absolute()
                    .top(if windows {
                        theme.layout.titlebar_base_height
                    } else {
                        px(0.)
                    })
                    .left(px(0.))
                    .right(px(0.))
                    .bottom(px(0.))
                    .child(overlay),
            )
        })
}
