// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 工具调用卡片的展开/折叠与参数、结果展示。

use std::borrow::Cow;

use gpui::{AnyElement, App, Div, FontWeight, Rgba, Window, div, prelude::*, px};

use crate::theme::Theme;
use crate::widgets;

use super::TimelineAction;

/// 工具调用的状态类别，用来呈现徽章与箭头颜色。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolStatusKind {
    Inputting,
    Running,
    Succeeded,
    Failed,
}

pub struct ToolView<'a> {
    pub id: &'a str,
    pub name: &'a str,
    pub open: bool,
    pub status: ToolStatusKind,
    /// 展开时才存在；折叠状态不构造详情，避免格式化未展示的参数。
    pub detail: Option<ToolDetailView<'a>>,
}

pub enum ToolDetailView<'a> {
    Inputting(&'a str),
    Running(Cow<'a, str>),
    Succeeded {
        input: Cow<'a, str>,
        output: &'a str,
    },
    Failed {
        input: Option<Cow<'a, str>>,
        error: &'a str,
    },
}

fn status_text(theme: &Theme, status: ToolStatusKind) -> (&'static str, Rgba) {
    match status {
        ToolStatusKind::Inputting => ("生成参数中", theme.colors.text_muted),
        ToolStatusKind::Running => ("运行中", theme.colors.accent),
        ToolStatusKind::Succeeded => ("已完成", theme.colors.success),
        ToolStatusKind::Failed => ("失败", theme.colors.danger),
    }
}

pub(super) fn tool_card<F>(theme: &Theme, tool: &ToolView<'_>, on_action: &F) -> AnyElement
where
    F: Fn(TimelineAction, &mut Window, &mut App) + Clone + 'static,
{
    let (label, color) = status_text(theme, tool.status);
    let header = div()
        .flex()
        .items_center()
        .gap(px(8.))
        .w_full()
        .child(
            div()
                .text_size(px(13.))
                .line_height(px(20.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.colors.text_base)
                .child(if tool.name.is_empty() {
                    "工具调用".to_owned()
                } else {
                    tool.name.to_owned()
                }),
        )
        .child(widgets::badge(theme, label, widgets::BadgeVariant::Neutral))
        .child(
            div()
                .text_size(px(12.))
                .text_color(color)
                .child(if tool.open { "▾" } else { "▸" }),
        );

    let on_action = on_action.clone();
    let tool_id = tool.id.to_owned();
    let mut card = div()
        .id(format!("session-tool-{}", tool.id))
        .flex()
        .flex_col()
        .gap(px(8.))
        .w_full()
        .p(px(10.))
        .rounded(theme.layout.menu_item_radius)
        .border_1()
        .border_color(theme.colors.hairline)
        .bg(theme.colors.raised_bg)
        .cursor_pointer()
        .hover(|style| style.bg(theme.colors.hover_bg))
        .on_click(move |_, window, cx| {
            on_action(TimelineAction::ToggleTool(tool_id.clone()), window, cx);
        })
        .child(header);

    if let Some(detail) = &tool.detail {
        card = card.child(tool_detail(theme, detail));
    }
    card.into_any_element()
}

fn tool_detail(theme: &Theme, detail: &ToolDetailView<'_>) -> Div {
    let mut body = div().flex().flex_col().gap(px(6.)).w_full();
    match detail {
        ToolDetailView::Inputting(raw) if !raw.is_empty() => {
            body = body.child(detail_label(theme, "参数"));
            body = body.child(code_block(theme, raw, theme.colors.text_secondary));
        }
        ToolDetailView::Inputting(_) => {
            body = body.child(detail_label(theme, "参数"));
        }
        ToolDetailView::Running(input) => {
            body = body.child(detail_label(theme, "参数"));
            body = body.child(code_block(theme, input, theme.colors.text_secondary));
        }
        ToolDetailView::Succeeded { input, output } => {
            body = body.child(detail_label(theme, "参数"));
            body = body.child(code_block(theme, input, theme.colors.text_secondary));
            body = body.child(detail_label(theme, "结果"));
            body = body.child(code_block(theme, output, theme.colors.text_secondary));
        }
        ToolDetailView::Failed { input, error } => {
            if let Some(input) = input {
                body = body.child(detail_label(theme, "参数"));
                body = body.child(code_block(theme, input, theme.colors.text_secondary));
            }
            body = body.child(detail_label(theme, "错误"));
            body = body.child(code_block(theme, error, theme.colors.danger));
        }
    }
    body
}

fn detail_label(theme: &Theme, text: &'static str) -> Div {
    div()
        .text_size(px(11.))
        .line_height(px(16.))
        .text_color(theme.colors.text_muted)
        .child(text)
}

fn code_block(theme: &Theme, text: &str, color: Rgba) -> Div {
    div()
        .w_full()
        .p(px(8.))
        .rounded(theme.layout.menu_item_radius)
        .bg(theme.colors.main_bg)
        .text_size(px(12.))
        .line_height(px(18.))
        .text_color(color)
        .child(text.to_owned())
}
