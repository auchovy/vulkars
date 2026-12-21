// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 时间线消息：用户气泡与助手内容片段。

use std::borrow::Cow;

use gpui::{AnyElement, App, Div, FontWeight, Window, div, prelude::*, px};

use crate::markdown::{self, MarkdownKind};
use crate::selection::SelectionHandle;
use crate::theme::Theme;
use crate::widgets;

use super::tool;
use super::{TimelineAction, ToolView};

/// 单条时间线消息的视图。
pub enum MessageView<'a> {
    User(UserMessageView<'a>),
    Assistant(AssistantMessageView<'a>),
}

pub struct UserMessageView<'a> {
    /// 消息 id，用于生成稳定的文本块标识。
    pub id: &'a str,
    /// 所有文本片段以换行合并后的内容。
    pub text: Cow<'a, str>,
    pub files: Vec<FileChipView<'a>>,
}

pub struct AssistantMessageView<'a> {
    /// 消息 id，用于生成稳定的文本块标识。
    pub id: &'a str,
    pub parts: Vec<PartView<'a>>,
    pub streaming: bool,
}

pub enum PartView<'a> {
    Text(TextBlockView<'a>),
    Reasoning(ReasoningView<'a>),
    Tool(ToolView<'a>),
    File(FileChipView<'a>),
}

pub struct TextBlockView<'a> {
    pub ordinal: u32,
    pub step_title: Option<&'a str>,
    pub text: &'a str,
    pub streaming: bool,
}

pub struct ReasoningView<'a> {
    pub text: &'a str,
    pub streaming: bool,
}

pub struct FileChipView<'a> {
    pub label: &'a str,
}

pub(super) fn render<F>(
    theme: &Theme,
    message: &MessageView<'_>,
    selection: &SelectionHandle,
    on_action: &F,
) -> AnyElement
where
    F: Fn(TimelineAction, &mut Window, &mut App) + Clone + 'static,
{
    match message {
        MessageView::User(user) => user_bubble(theme, user, selection),
        MessageView::Assistant(assistant) => {
            assistant_message(theme, assistant, selection, on_action)
        }
    }
}

fn user_bubble(
    theme: &Theme,
    message: &UserMessageView<'_>,
    selection: &SelectionHandle,
) -> AnyElement {
    let mut bubble = div().flex().flex_col().gap(px(6.));
    if !message.text.is_empty() {
        bubble = bubble.child(markdown::render_selectable(
            theme,
            message.text.as_ref(),
            MarkdownKind::Input,
            selection,
            format!("{}:user", message.id),
        ));
    }
    for file in &message.files {
        bubble = bubble.child(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(widgets::badge(theme, file.label, widgets::BadgeVariant::Subtle)),
        );
    }
    div()
        .flex()
        .justify_end()
        .w_full()
        .child(
            div()
                .max_w(px(520.))
                .px(px(12.))
                .py(px(8.))
                .rounded(theme.layout.menu_radius)
                .bg(theme.colors.raised_bg)
                .border_1()
                .border_color(theme.colors.hairline)
                .child(bubble),
        )
        .into_any_element()
}

fn assistant_message<F>(
    theme: &Theme,
    message: &AssistantMessageView<'_>,
    selection: &SelectionHandle,
    on_action: &F,
) -> AnyElement
where
    F: Fn(TimelineAction, &mut Window, &mut App) + Clone + 'static,
{
    let mut column = div().flex().flex_col().gap(px(8.)).w_full();
    for part in &message.parts {
        let element = match part {
            PartView::Text(text) => text_block(theme, message.id, text, selection),
            PartView::Reasoning(reasoning) => reasoning_block(theme, reasoning),
            PartView::Tool(tool) => tool::tool_card(theme, tool, on_action),
            PartView::File(file) => file_chip(theme, file),
        };
        column = column.child(element);
    }
    if message.parts.is_empty() && message.streaming {
        column = column.child(stream_cursor(theme));
    }
    column.into_any_element()
}

fn text_block(
    theme: &Theme,
    message_id: &str,
    part: &TextBlockView<'_>,
    selection: &SelectionHandle,
) -> AnyElement {
    let mut block = div().flex().flex_col().gap(px(4.)).w_full();
    if let Some(title) = part
        .step_title
        .map(str::trim)
        .filter(|title| !title.is_empty())
    {
        block = block.child(widgets::section_label(theme, "步骤"));
        block = block.child(
            div()
                .text_size(px(12.))
                .line_height(px(18.))
                .text_color(theme.colors.text_muted)
                .child(title.to_owned()),
        );
    }
    let mut row = div().flex().flex_col().gap(px(2.)).w_full().child(
        markdown::render_selectable(
            theme,
            part.text,
            MarkdownKind::Answer,
            selection,
            format!("{message_id}:text:{}", part.ordinal),
        ),
    );
    if part.streaming {
        row = row.child(stream_cursor(theme));
    }
    block.child(row).into_any_element()
}

fn reasoning_block(theme: &Theme, part: &ReasoningView<'_>) -> AnyElement {
    let mut block = div()
        .flex()
        .flex_col()
        .gap(px(4.))
        .p(px(8.))
        .rounded(theme.layout.menu_item_radius)
        .bg(theme.colors.raised_bg)
        .child(
            div()
                .text_size(px(12.))
                .line_height(px(18.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.colors.text_secondary)
                .child("思考过程"),
        );
    if !part.text.trim().is_empty() {
        block = block.child(
            div()
                .text_size(px(12.))
                .line_height(px(18.))
                .text_color(theme.colors.text_secondary)
                .child(part.text.to_owned()),
        );
    }
    if part.streaming {
        block = block.child(stream_cursor(theme));
    }
    block.into_any_element()
}

fn file_chip(theme: &Theme, file: &FileChipView<'_>) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap(px(6.))
        .child(widgets::badge(theme, file.label, widgets::BadgeVariant::Subtle))
        .into_any_element()
}

fn stream_cursor(theme: &Theme) -> Div {
    div()
        .w(px(7.))
        .h(px(15.))
        .rounded(px(2.))
        .bg(theme.colors.accent)
}
