// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 语音通话浮层：面板、电平、控制按钮与字幕。

use gpui::{
    App, ClickEvent, CursorStyle, Div, FontWeight, SharedString, Stateful, Window, div, prelude::*,
    px,
};

use theme::{Theme, ui_rem};

/// 字幕行视图。
pub struct CaptionView<'a> {
    pub speaker: &'a str,
    pub text: &'a str,
}

/// 浮层只读视图。
pub struct CallView<'a> {
    pub panel_open: bool,
    pub can_start: bool,
    pub can_rejoin: bool,
    pub can_mute: bool,
    /// 挂断按钮是否可操作；没有绑定回调时为 false。
    pub can_end: bool,
    /// 字幕开关是否可操作；没有绑定回调时为 false。
    pub can_toggle_captions: bool,
    pub muted: bool,
    pub connecting: bool,
    pub failure: Option<&'a str>,
    pub title: &'a str,
    pub level: f64,
    pub expanded: bool,
    pub captions: &'a [CaptionView<'a>],
    pub latest_caption: Option<&'a CaptionView<'a>>,
}

/// 浮层按钮动作。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverlayAction {
    Start,
    End,
    ToggleMute,
    Rejoin,
    ToggleCaptions,
}

/// 渲染语音浮层；面板未打开且不可呼叫时返回空元素。
pub fn render<F>(theme: &Theme, view: &CallView<'_>, on_action: F) -> Div
where
    F: Fn(OverlayAction, &ClickEvent, &mut Window, &mut App) + Clone + 'static,
{
    if !view.panel_open {
        return if view.can_start {
            render_call_action(theme, &on_action)
        } else {
            div()
        };
    }

    let mut panel = div()
        .w(px(340.))
        .p(px(6.))
        .pl(px(12.))
        .flex()
        .flex_col()
        .rounded(px(8.))
        .bg(theme.colors.titlebar_bg)
        .border(px(1.))
        .border_color(theme.colors.hairline)
        .shadow(theme.menu_shadow())
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(4.))
                .min_h(px(28.))
                .child(render_level(theme, view.level))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .ml(px(4.))
                        .truncate()
                        .text_size(ui_rem(14.))
                        .line_height(ui_rem(20.))
                        .text_color(theme.colors.text_base)
                        .child(view.title.to_owned()),
                )
                .when(view.can_rejoin, |el| {
                    el.child(small_button(
                        theme,
                        "voice-rejoin",
                        "重新加入",
                        false,
                        true,
                        OverlayAction::Rejoin,
                        &on_action,
                    ))
                })
                .child(small_button(
                    theme,
                    "voice-mute",
                    if view.muted { "取消静音" } else { "静音" },
                    !view.can_mute,
                    false,
                    OverlayAction::ToggleMute,
                    &on_action,
                ))
                .child(small_button(
                    theme,
                    "voice-end",
                    "挂断",
                    !view.can_end,
                    false,
                    OverlayAction::End,
                    &on_action,
                ))
                .child(small_button(
                    theme,
                    "voice-captions",
                    if view.expanded {
                        "隐藏字幕"
                    } else {
                        "显示字幕"
                    },
                    !view.can_toggle_captions,
                    false,
                    OverlayAction::ToggleCaptions,
                    &on_action,
                )),
        );

    if view.connecting {
        panel = panel.child(
            div()
                .mt(px(4.))
                .mb(px(2.))
                .pr(px(6.))
                .text_size(ui_rem(14.))
                .line_height(ui_rem(20.))
                .text_color(theme.colors.text_secondary)
                .child("正在连接…"),
        );
    }

    if let Some(failure) = view.failure {
        panel = panel.child(
            div()
                .mt(px(4.))
                .mb(px(2.))
                .pr(px(6.))
                .text_size(ui_rem(14.))
                .line_height(ui_rem(20.))
                .text_color(theme.colors.danger)
                .child(failure.to_owned()),
        );
    }

    if view.expanded {
        panel = panel.child(
            div()
                .id("voice-captions-scroll")
                .max_h(px(160.))
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .pb(px(2.))
                .children(
                    view.captions
                        .iter()
                        .map(|caption| caption_row(theme, caption)),
                ),
        );
    } else if let Some(latest) = view.latest_caption {
        panel = panel.child(caption_row(theme, latest).line_clamp(2));
    }

    panel
}

fn render_call_action<F>(theme: &Theme, on_action: &F) -> Div
where
    F: Fn(OverlayAction, &ClickEvent, &mut Window, &mut App) + Clone + 'static,
{
    let button = div()
        .id("voice-start")
        .h(px(26.))
        .px(px(12.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(8.))
        .text_size(ui_rem(12.))
        .line_height(ui_rem(20.))
        .font_weight(FontWeight::MEDIUM)
        .bg(theme.colors.accent_bg)
        .text_color(theme.colors.on_accent)
        .cursor_pointer()
        .hover(|style| style.opacity(0.9))
        .on_click(click(on_action, OverlayAction::Start))
        .child("呼叫");

    div().flex().justify_end().pt(px(4.)).child(button)
}

fn render_level(theme: &Theme, level: f64) -> Div {
    let filled = (level.clamp(0.0, 1.0) * 32.0) as f32;
    div()
        .w(px(32.))
        .h(px(4.))
        .flex_shrink_0()
        .overflow_hidden()
        .rounded(px(4.))
        .bg(theme.colors.active_bg)
        .child(div().h(px(4.)).w(px(filled)).bg(theme.colors.accent))
}

fn caption_row(theme: &Theme, caption: &CaptionView<'_>) -> Div {
    div()
        .mt(px(4.))
        .mb(px(2.))
        .pr(px(6.))
        .flex()
        .items_start()
        .gap(px(4.))
        .text_size(ui_rem(14.))
        .line_height(ui_rem(20.))
        .text_color(theme.colors.text_base)
        .child(
            div()
                .flex_shrink_0()
                .text_color(theme.colors.text_secondary)
                .child(caption.speaker.to_owned()),
        )
        .child(div().min_w(px(0.)).child(caption.text.to_owned()))
}

fn small_button<F>(
    theme: &Theme,
    id: &'static str,
    label: impl Into<SharedString>,
    disabled: bool,
    outline: bool,
    action: OverlayAction,
    on_action: &F,
) -> Stateful<Div>
where
    F: Fn(OverlayAction, &ClickEvent, &mut Window, &mut App) + Clone + 'static,
{
    let label = label.into();
    let base = div()
        .id(id)
        .h(px(24.))
        .px(px(8.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(6.))
        .text_size(ui_rem(12.))
        .line_height(ui_rem(20.))
        .font_weight(FontWeight::NORMAL)
        .text_color(if disabled {
            theme.colors.text_muted
        } else {
            theme.colors.text_base
        })
        .when(outline, |el| {
            el.bg(theme.colors.raised_bg)
                .border(px(1.))
                .border_color(theme.colors.border_base)
        })
        .child(label);

    if disabled {
        base.opacity(0.5).cursor(CursorStyle::OperationNotAllowed)
    } else {
        base.cursor_pointer()
            .hover(|style| style.bg(theme.colors.active_bg))
            .on_click(click(on_action, action))
    }
}

fn click<F>(
    on_action: &F,
    action: OverlayAction,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static
where
    F: Fn(OverlayAction, &ClickEvent, &mut Window, &mut App) + Clone + 'static,
{
    let handler = on_action.clone();
    move |event, window, cx| handler(action, event, window, cx)
}
