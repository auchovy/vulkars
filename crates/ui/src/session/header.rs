// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 会话头视觉组件：标题、状态徽章、token 用量与常用操作按钮。
//!
//! 视图数据由调用方投影，按钮点击只回传 [`HeaderAction`]；文案与可用性判定
//! 留在 app 层。

use gpui::{AnyElement, App, Div, FontWeight, Stateful, Window, div, prelude::*, px};

use crate::theme::Theme;
use crate::widgets::{self, BadgeVariant, ButtonVariant};

/// 会话头整体视图。
pub struct HeaderView<'a> {
    pub title: &'a str,
    pub status_label: &'a str,
    pub status_variant: BadgeVariant,
    pub usage: Option<HeaderUsageView>,
    pub reverted: bool,
    pub actions: &'a [HeaderActionView<'a>],
}

/// token 用量显示数据；为零时调用方传 `None`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HeaderUsageView {
    pub input_tokens: u64,
    pub output_tokens: u64,
}

/// 单个操作按钮的投影。
pub struct HeaderActionView<'a> {
    /// 命令标识，用于生成按钮元素 id。
    pub id: &'a str,
    pub label: &'a str,
    pub variant: ButtonVariant,
    pub enabled: bool,
}

/// 会话头按钮点击动作；`usize` 指向 [`HeaderView::actions`] 下标。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeaderAction {
    Command(usize),
}

/// 渲染会话头；没有会话信息时仍展示“新会话”占位与可用操作。
pub fn render<F>(theme: &Theme, view: &HeaderView<'_>, on_action: F) -> AnyElement
where
    F: Fn(HeaderAction, &mut Window, &mut App) + Clone + 'static,
{
    let left = div()
        .flex()
        .items_center()
        .gap(px(8.))
        .min_w(px(0.))
        .child(
            div()
                .text_size(px(15.))
                .line_height(px(22.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.colors.text_base)
                .child(view.title.to_owned()),
        )
        .child(widgets::badge(
            theme,
            view.status_label,
            view.status_variant,
        ))
        .when_some(view.usage, |el, usage| {
            el.child(widgets::badge(
                theme,
                format!(
                    "输入 {} · 输出 {}",
                    usage.input_tokens, usage.output_tokens
                ),
                BadgeVariant::Subtle,
            ))
        })
        .when(view.reverted, |el| {
            el.child(widgets::badge(theme, "已回退", BadgeVariant::Neutral))
        });

    let actions = view
        .actions
        .iter()
        .enumerate()
        .map(|(index, action)| header_button(theme, action, index, &on_action))
        .collect::<Vec<_>>();

    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.))
        .w_full()
        .h(theme.layout.titlebar_height)
        .px(px(24.))
        .bg(theme.colors.main_bg)
        .child(left)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .flex_shrink_0()
                .children(actions),
        )
        .into_any_element()
}

fn header_button<F>(
    theme: &Theme,
    action: &HeaderActionView<'_>,
    index: usize,
    on_action: &F,
) -> Stateful<Div>
where
    F: Fn(HeaderAction, &mut Window, &mut App) + Clone + 'static,
{
    let on_action = on_action.clone();
    widgets::button(
        theme,
        format!("session-header-{}", action.id),
        action.label,
        action.variant,
        !action.enabled,
        move |_, window, cx| on_action(HeaderAction::Command(index), window, cx),
    )
}
