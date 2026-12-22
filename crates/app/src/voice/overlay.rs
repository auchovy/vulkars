// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 语音通话浮层的数据投影与动作接线；视觉组件位于 `crate::voice::view`。

use std::sync::Arc;

use gpui::{App, ClickEvent, Div, Window};

use theme::Theme;
use crate::voice::view::{CallView, CaptionView, OverlayAction};

use super::machine::{VoiceCallView, VoiceCaption};

/// 浮层按钮的点击回调；主 agent 用它把事件派发到 [`super::machine::transition_voice_call`]。
pub type VoiceAction = Arc<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

/// 浮层各按钮的操作入口；未设置的回调对应按钮禁用或隐藏，避免点击无响应。
#[derive(Clone, Default)]
pub struct VoiceOverlayActions {
    pub start: Option<VoiceAction>,
    pub end: Option<VoiceAction>,
    pub toggle_mute: Option<VoiceAction>,
    pub rejoin: Option<VoiceAction>,
    pub toggle_captions: Option<VoiceAction>,
}

/// 只渲染语音浮层，不挂交互回调。
///
/// `expanded` 为 true 时展示可滚动的字幕列表，否则只展示最新一条字幕。
pub fn render_overlay(theme: &Theme, view: &VoiceCallView, expanded: bool) -> Div {
    render_overlay_with(theme, view, expanded, &VoiceOverlayActions::default())
}

/// 渲染语音浮层并绑定按钮回调。面板未打开且不可呼叫时返回空元素。
pub fn render_overlay_with(
    theme: &Theme,
    view: &VoiceCallView,
    expanded: bool,
    actions: &VoiceOverlayActions,
) -> Div {
    let captions: Vec<CaptionView<'_>> = view.captions.iter().map(caption_view).collect();
    let latest = view.latest_caption.as_ref().map(caption_view);
    let failure = view.failure.map(|failure| failure.message());
    let projected = CallView {
        panel_open: view.panel_open,
        can_start: view.can_start && actions.start.is_some(),
        can_rejoin: view.can_rejoin && actions.rejoin.is_some(),
        can_mute: view.can_mute && actions.toggle_mute.is_some(),
        can_end: view.panel_open && actions.end.is_some(),
        can_toggle_captions: view.panel_open && actions.toggle_captions.is_some(),
        muted: view.muted,
        connecting: view.connecting,
        failure,
        title: &view.title,
        level: view.level,
        expanded,
        captions: &captions,
        latest_caption: latest.as_ref(),
    };

    let actions = actions.clone();
    let on_action =
        move |action: OverlayAction, event: &ClickEvent, window: &mut Window, cx: &mut App| {
            let handler = match action {
                OverlayAction::Start => actions.start.as_ref(),
                OverlayAction::End => actions.end.as_ref(),
                OverlayAction::ToggleMute => actions.toggle_mute.as_ref(),
                OverlayAction::Rejoin => actions.rejoin.as_ref(),
                OverlayAction::ToggleCaptions => actions.toggle_captions.as_ref(),
            };
            if let Some(handler) = handler {
                handler(event, window, cx);
            }
        };

    crate::voice::view::render(theme, &projected, on_action)
}

fn caption_view(caption: &VoiceCaption) -> CaptionView<'_> {
    CaptionView {
        speaker: caption.speaker.label(),
        text: &caption.text,
    }
}
