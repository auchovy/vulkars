// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 根壳层布局：标题栏、左侧栏、主区域、右侧面板、底部终端停靠与顶部连接横幅。

use gpui::{Div, MouseButton, Pixels, div, prelude::*, px};

use theme::{Theme, ui_rem};
use ui::widgets;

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
    /// 右侧面板当前的动画宽度，用于在内容行里为面板留出占位。
    pub side_panel_width: Pixels,
    /// 窗口是否已最大化；弹窗遮罩之上重绘 Windows 系统窗口按钮需要它。
    pub maximized: bool,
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
    let main_column = div()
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
                            .text_size(ui_rem(12.))
                            .line_height(ui_rem(16.))
                            .text_color(if banner.accent {
                                theme.colors.accent
                            } else {
                                theme.colors.text_secondary
                            })
                            .child(banner.text.to_owned()),
                    ),
            )
        });
    let row = div()
        .relative()
        .flex_1()
        .min_h(px(0.))
        .flex()
        .flex_row()
        .when_some(sidebar, |el, sidebar| el.child(sidebar))
        .child(main_column);
    let row = if windows {
        row.when_some(side_panel, |el, side_panel| el.child(side_panel))
    } else {
        let has_side_panel = side_panel.is_some();
        row.when(has_side_panel, |el| {
            el.child(
                div()
                    .w(view.side_panel_width)
                    .h_full()
                    .flex_shrink_0(),
            )
        })
        .when_some(side_panel, |el, side_panel| {
            // 非 Windows 的右侧面板从窗口顶部开始，盖住标题栏右侧占位段：
            // 面板的左边框与内容在视觉上成为一整块面板。
            el.child(
                div()
                    .absolute()
                    .top(px(-theme.layout.titlebar_base_height.as_f32()))
                    .right(px(0.))
                    .bottom(px(0.))
                    .w(view.side_panel_width)
                    .child(side_panel),
            )
        })
    };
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
        .font(theme.typography.sans_font())
        .text_size(ui_rem(14.))
        .line_height(ui_rem(22.))
        .text_color(theme.colors.text_base)
        // 点击非输入控件或空白区域时让文本输入框失焦；输入控件自身的
        // `track_focus` 会先聚焦并 prevent_default，不会在这里被误清。
        .on_mouse_down(MouseButton::Left, |_, window, cx| {
            widgets::blur_on_press(window, cx);
        })
        .child(titlebar)
        .child(row)
        .when_some(overlay, |el, overlay| {
            let layer = div()
                // Windows 全窗层从标题栏下方开始，标题栏由遮罩条单独压暗；
                // 右上角系统按钮在遮罩之上重绘，保持可见可点。
                .absolute()
                .top(if windows {
                    theme.layout.titlebar_base_height
                } else {
                    px(0.)
                })
                .left(px(0.))
                .right(px(0.))
                .bottom(px(0.))
                .child(overlay);
            if windows {
                el.child(titlebar_scrim(theme))
                    .child(layer)
                    .child(super::titlebar::window_controls(
                        theme,
                        view.maximized,
                        theme.layout.titlebar_base_height,
                    ))
            } else {
                el.child(layer)
            }
        })
}

/// Windows 下弹窗打开时压暗标题栏的遮罩条：与下方全窗遮罩连成一片。
fn titlebar_scrim(theme: &Theme) -> Div {
    div()
        .absolute()
        .top(px(0.))
        .left(px(0.))
        .right(px(0.))
        .h(theme.layout.titlebar_base_height)
        .bg(theme.colors.scrim)
        .occlude()
}
