// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! Windows 会话面板头部（对应 Electron `session-panel-head.tsx`）。
//!
//! 标题栏在 Windows 上只承担 caption strip，会话的返回/前进、标题、
//! 工作区徽章、review 开关与视图标签整体下移到工作区面板头部：
//! 高 66px（40px 标题行 + 26px 视图标签行）、左右内边距 20px、底部 1px 边线。

use gpui::{App, ClickEvent, Div, FontWeight, Window, div, prelude::*, px};

use ui::icons::Icon;
use crate::shell::layout::MainView;
use crate::shell::view::titlebar::{history_button, review_button, session_tab, workspace_badge};
use theme::{Theme, ui_rem};

/// 会话面板头部视图数据。
pub struct PanelHeadView<'a> {
    pub title: &'a str,
    pub workspace: Option<&'a str>,
    pub branch: Option<&'a str>,
    /// 右侧面板是否已打开；打开时开关移入侧面板头部，这里不再重复渲染。
    pub review_open: bool,
    /// 会话主区域当前视图，决定「对话 / 上下文」标签的选中态。
    pub main_view: &'a MainView,
}

/// 渲染 Windows 会话面板头部。
pub fn render(
    theme: &Theme,
    view: &PanelHeadView<'_>,
    on_review: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_main_view: impl Fn(MainView, &mut Window, &mut App) + Clone + 'static,
) -> Div {
    div()
        .w_full()
        .h(theme.layout.panel_head_height)
        .flex_shrink_0()
        .flex()
        .flex_col()
        .px(px(20.))
        .border_b_1()
        .border_color(theme.colors.border_base)
        .child(
            div()
                .h(theme.layout.titlebar_base_height)
                .w_full()
                .flex_shrink_0()
                .flex()
                .items_center()
                .gap(px(4.))
                // 会话内暂无前进/后退栈，两个按钮以禁用态展示，不绑定点击。
                .child(history_button(theme, Icon::NewOutlineArrowLeft))
                .child(history_button(theme, Icon::NewOutlineArrowRight))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(
                            div()
                                .min_w(px(0.))
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .px(px(4.))
                                .text_size(ui_rem(14.))
                                .line_height(ui_rem(20.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(theme.colors.text_main)
                                .child(view.title.to_owned()),
                        )
                        .when_some(view.workspace, |el, workspace| {
                            el.child(workspace_badge(theme, workspace, view.branch))
                        }),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .when(!view.review_open, |el| {
                            el.child(review_button(theme, on_review))
                        }),
                ),
        )
        .child(
            div()
                .h(theme.layout.titlebar_views_height)
                .w_full()
                .flex_shrink_0()
                .flex()
                .items_center()
                .gap(px(20.))
                .child(session_tab(
                    theme,
                    0,
                    "对话",
                    !matches!(view.main_view, MainView::Context),
                    {
                        let on_main_view = on_main_view.clone();
                        move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                            on_main_view(MainView::Chat, window, cx)
                        }
                    },
                ))
                .child(session_tab(
                    theme,
                    1,
                    "上下文",
                    matches!(view.main_view, MainView::Context),
                    move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                        on_main_view(MainView::Context, window, cx)
                    },
                )),
        )
}
