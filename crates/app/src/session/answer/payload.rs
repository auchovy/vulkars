// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 回答页的节点内容行：输入气泡、正文、思考、工具、通知、上下文、错误与重试。

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    App, AnyElement, ClickEvent, Div, FontWeight, MouseButton, MouseDownEvent, SharedString,
    Window, div, prelude::*, px,
};
use serde_json::Value;
use timeline::message::{ToolPart, ToolState};
use timeline::shared::SharedText;
use timeline::tool::{self, ToolInput};
use timeline::types::{
    ContextChange, ContextSource, NodePayload, NoticeKind, ProcessActivity, SettledMemory,
    TimelineNode, WakeOutcome, WakeReport, WakeSource,
};
use ui::icons::Icon;
use ui::markdown::{self, MarkdownKind};
use ui::widgets::{SelectableText, SpinnerState, hairline};

use crate::composer::QuoteSelection;

use super::edit;
use super::fold::{self, Disclosure};
use super::labels;
use super::scroll::capped_scroll;
use super::tree::tree;
use super::{Ctx, flow_icon, memory, pre_text, spinner_slot};

/// 渲染一个节点行；隐藏节点返回空元素。
pub(crate) fn node_row(
    ctx: &Ctx,
    node: &TimelineNode,
    live: bool,
    default_open: bool,
    leading_thought: bool,
) -> AnyElement {
    if node.is_hidden() {
        return div().into_any_element();
    }
    let row_open = ctx.open_rows.contains(&node.key) || default_open;
    let inner = match &node.payload {
        NodePayload::Input {
            text,
            files,
            skills,
            ..
        } => input_bubble(
            ctx,
            &node.key,
            text,
            files.as_deref(),
            skills.as_deref(),
            row_open,
        ),
        NodePayload::Assistant { text, streaming } => {
            assistant_row(ctx, node, text, *streaming)
        }
        NodePayload::Reasoning { text, streaming } => {
            reasoning_row(ctx, node, text, *streaming, live, leading_thought, row_open)
        }
        NodePayload::Tool { tool } => tool_row(ctx, node, tool, row_open),
        NodePayload::Notice {
            text,
            detail,
            notice,
            memories,
            wake,
        } => notice_row(
            ctx,
            node,
            text,
            detail.as_ref(),
            *notice,
            memories.as_deref(),
            wake.as_ref(),
            row_open,
        ),
        NodePayload::Context { sources, change } => {
            context_row(ctx, node, sources, *change, row_open)
        }
        NodePayload::Error { text } => error_row(ctx, text),
        NodePayload::Retry { attempt, text } => retry_row(ctx, node, *attempt, text, row_open),
    };
    div()
        .flex()
        .flex_col()
        .min_w(px(0.))
        .child(inner)
        .into_any_element()
}

fn assistant_row(
    ctx: &Ctx,
    node: &TimelineNode,
    text: &SharedText,
    streaming: bool,
) -> AnyElement {
    let mut body = div()
        .flex()
        .flex_col()
        .min_w(px(0.))
        .child(ctx.markdown_selectable(
            &node.key,
            text,
            Some(text.origin()),
            MarkdownKind::Answer,
            streaming,
            format!("{}:", node.key),
        ));
    if ctx.closing_reply(node.turn) == Some(node.key.as_str()) && !text.trim().is_empty() {
        body = body.child(reply_footer(ctx, &node.key, text));
    }
    body.into_any_element()
}

/// 渲染顶层 assistant 正文的单个 Markdown 块，末块附带回复操作区。
pub(crate) fn assistant_block(
    ctx: &Ctx,
    node: &TimelineNode,
    text: &SharedText,
    streaming: bool,
    block: usize,
) -> AnyElement {
    let doc = ctx
        .docs
        .doc(&node.key, text, Some(text.origin()), streaming);
    let total = doc.block_count();
    if block >= total {
        return div().into_any_element();
    }
    let prefix = SharedString::from(format!("{}:", node.key));
    let rendered = markdown::render_doc_block(
        ctx.theme,
        &doc,
        text,
        block,
        MarkdownKind::Answer,
        Some((ctx.selection, prefix)),
    );
    let mut body = div()
        .flex()
        .flex_col()
        .min_w(px(0.))
        .child(rendered);
    if block + 1 == total
        && ctx.closing_reply(node.turn) == Some(node.key.as_str())
        && !text.trim().is_empty()
    {
        body = body.child(reply_footer(ctx, &node.key, text));
    }
    body.into_any_element()
}

fn reply_footer(ctx: &Ctx, node_key: &str, text: &SharedText) -> Div {
    let colors = ctx.theme.colors;
    let copy = ctx.copy_shared(text.clone());
    let selection = ctx.selection.clone();
    let full_text = text.clone();
    let pending = Rc::new(RefCell::new(None::<String>));
    let on_down = {
        let selection = selection.clone();
        let full_text = full_text.clone();
        let pending = pending.clone();
        move |event: &MouseDownEvent, window: &mut Window, cx: &mut App| {
            if event.button != MouseButton::Left {
                return;
            }
            let quoted = selection
                .selected_text()
                .unwrap_or_else(|| full_text.to_string());
            *pending.borrow_mut() = Some(quoted);
            ui::widgets::blur_on_press(window, cx);
            // 按钮位于选择层覆盖区内，阻止选择层在按下阶段清空选区。
            cx.stop_propagation();
        }
    };
    let quote = move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
        let captured = pending.borrow_mut().take();
        let quoted = captured
            .or_else(|| selection.selected_text())
            .unwrap_or_else(|| full_text.to_string());
        window.dispatch_action(Box::new(QuoteSelection { text: quoted.into() }), cx);
    };
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .pt(px(4.))
        .child(
            div()
                .id(SharedString::from(format!("reply-copy:{node_key}")))
                .flex()
                .items_center()
                .gap(px(4.))
                .text_size(px(ctx.theme.typography.body_size(12.)))
                .line_height(px(ctx.theme.typography.body_size(20.)))
                .text_color(colors.answer_ink_tertiary)
                .on_click(move |ev, window, cx| copy(ev, window, cx))
                .child(Icon::NewOutlineCopy.view(
                    ctx.theme.typography.body_size(14.),
                    colors.answer_ink_tertiary,
                ))
                .child(labels::COPY),
        )
        .child(
            div()
                .id(SharedString::from(format!("reply-quote:{node_key}")))
                .flex()
                .items_center()
                .gap(px(4.))
                .text_size(px(ctx.theme.typography.body_size(12.)))
                .line_height(px(ctx.theme.typography.body_size(20.)))
                .text_color(colors.answer_ink_tertiary)
                .capture_any_mouse_down(on_down)
                .on_click(quote)
                .child(labels::QUOTE),
        )
}

fn field<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key).and_then(Value::as_str)
}

/// 用户气泡的最大宽度。
const BUBBLE_MAX_WIDTH: f32 = 560.;
/// 气泡左右内边距之和；估算折行时要从气泡宽度里扣掉。
const BUBBLE_PADDING_X: f32 = 24.;
/// 折叠后气泡正文显示的最大高度。
const BUBBLE_FOLD_HEIGHT: f32 = 176.;

/// 估算文本在气泡内折行后占用的行数：全角字符按一个字宽，半角按 0.55 个字宽。
fn bubble_lines(ctx: &Ctx, text: &str) -> usize {
    let text = text.trim_end();
    if text.trim().is_empty() {
        return 0;
    }
    let per_line = ((BUBBLE_MAX_WIDTH - BUBBLE_PADDING_X)
        / ctx.theme.typography.body_size(14.))
    .max(1.);
    let mut lines = 0usize;
    for line in text.split('\n') {
        let width: f32 = line
            .chars()
            .map(|ch| if wide_char(ch) { 1. } else { 0.55 })
            .sum();
        lines += (width / per_line).ceil().max(1.) as usize;
    }
    lines
}

/// 气泡正文栏高能排下的行数；超过就该折叠。
fn bubble_fold_lines(ctx: &Ctx) -> usize {
    let line_height = ctx.theme.typography.body_size(22.);
    (BUBBLE_FOLD_HEIGHT / line_height).floor().max(1.) as usize
}

/// 东亚全宽字符：汉字、假名、谚文、全角标点与 emoji。
fn wide_char(ch: char) -> bool {
    matches!(
        ch as u32,
        0x1100..=0x115F
            | 0x2E80..=0xA4CF
            | 0xAC00..=0xD7A3
            | 0xF900..=0xFAFF
            | 0xFE30..=0xFE6F
            | 0xFF00..=0xFF60
            | 0xFFE0..=0xFFE6
            | 0x1F300..=0x1FAFF
            | 0x20000..=0x3FFFD
    )
}

fn input_bubble(
    ctx: &Ctx,
    key: &str,
    text: &SharedText,
    files: Option<&[Value]>,
    skills: Option<&[Value]>,
    expanded: bool,
) -> AnyElement {
    let colors = ctx.theme.colors;
    let files = files.unwrap_or(&[]);
    let is_image =
        |file: &&Value| field(file, "mime").is_some_and(|mime| mime.starts_with("image/"));
    let pictures: Vec<&Value> = files.iter().filter(is_image).collect();
    let links: Vec<&Value> = files.iter().filter(|file| !is_image(file)).collect();
    let has_text = !text.trim().is_empty() || !links.is_empty();
    let mut column = div()
        .flex()
        .flex_col()
        .items_end()
        .max_w(px(BUBBLE_MAX_WIDTH))
        .min_w(px(0.));
    if !pictures.is_empty() {
        let nodes: Vec<AnyElement> = pictures
            .iter()
            .map(|_| {
                div()
                    .w(px(120.))
                    .h(px(90.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(10.))
                    .border_1()
                    .border_color(colors.border_base)
                    .bg(colors.raised_bg)
                    .text_size(px(ctx.theme.typography.body_size(11.)))
                    .text_color(colors.answer_ink_tertiary)
                    .child(labels::IMAGE_UNAVAILABLE)
                    .into_any_element()
            })
            .collect();
        column = column.child(
            div()
                .flex()
                .flex_wrap()
                .justify_end()
                .gap(px(6.))
                .max_w(px(BUBBLE_MAX_WIDTH))
                .min_w(px(0.))
                .children(nodes),
        );
    }
    if let Some(skills) = skills.filter(|skills| !skills.is_empty()) {
        let names: Vec<&str> = skills
            .iter()
            .filter_map(|skill| field(skill, "name"))
            .collect();
        column = column.child(
            div()
                .flex()
                .min_w(px(0.))
                .items_center()
                .gap(px(4.))
                .text_size(px(ctx.theme.typography.body_size(12.)))
                .text_color(colors.answer_ink_tertiary)
                .child(Icon::AnswerSkill.view(
                    ctx.theme.typography.body_size(14.),
                    colors.answer_ink_tertiary,
                ))
                .child(
                    div()
                        .min_w(px(0.))
                        .truncate()
                        .child(format!("已加载技能 {}", names.join(", "))),
                ),
        );
    }
    if has_text {
        let lines = bubble_lines(ctx, text) + links.len();
        let long = lines > bubble_fold_lines(ctx);
        let folded = long && !expanded;
        let mut content = div().flex().flex_col().gap(px(4.)).min_w(px(0.));
        if !text.is_empty() {
            if labels::has_markdown_syntax(text) {
                let doc_key = format!("{key}:input");
                content = content.child(ctx.markdown_selectable(
                    &doc_key,
                    text,
                    Some(text.origin()),
                    MarkdownKind::Input,
                    false,
                    format!("{key}:input"),
                ));
            } else {
                content = content.child(div().min_w(px(0.)).child(SelectableText::new(
                    SharedString::from(format!("{key}:input")),
                    text.to_string(),
                    ctx.selection.clone(),
                    colors.quote_highlight_bg,
                )));
            }
        }
        if !links.is_empty() {
            let link_nodes: Vec<AnyElement> = links
                .iter()
                .map(|file| {
                    let name = field(file, "name").unwrap_or(labels::ATTACHMENT_ALT);
                    div()
                        .flex()
                        .min_w(px(0.))
                        .items_center()
                        .gap(px(4.))
                        .text_color(colors.answer_ink_secondary)
                        .child(div().flex_shrink_0().child(Icon::FileDocument.view(
                            ctx.theme.typography.body_size(14.),
                            colors.answer_ink_secondary,
                        )))
                        .child(div().min_w(px(0.)).truncate().child(name.to_string()))
                        .into_any_element()
                })
                .collect();
            content = content.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .min_w(px(0.))
                    .children(link_nodes),
            );
        }
        if folded {
            content = content.max_h(px(BUBBLE_FOLD_HEIGHT)).overflow_hidden();
        }
        let mut bubble = div()
            .flex()
            .flex_col()
            .items_start()
            .max_w(px(BUBBLE_MAX_WIDTH))
            .min_w(px(0.))
            .rounded(px(14.))
            .px(px(12.))
            .py(px(8.))
            .bg(colors.user_bubble_bg)
            .text_color(colors.answer_ink)
            .text_size(px(ctx.theme.typography.body_size(14.)))
            .line_height(px(ctx.theme.typography.body_size(22.)))
            .child(content);
        if long {
            let toggle = ctx.toggle_row(key);
            bubble = bubble.child(
                div()
                    .id(SharedString::from(format!("input-fold:{key}")))
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .text_size(px(ctx.theme.typography.body_size(12.)))
                    .text_color(colors.answer_ink_tertiary)
                    .on_click(move |ev, window, cx| toggle(ev, window, cx))
                    .child(if expanded {
                        labels::SHOW_LESS
                    } else {
                        labels::READ_MORE
                    })
                    .child(Icon::NewChevronDown.view(
                        ctx.theme.typography.body_size(14.),
                        colors.answer_ink_tertiary,
                    )),
            );
        }
        column = column.child(bubble);
    }
    div()
        .flex()
        .w_full()
        .justify_end()
        .child(column)
        .into_any_element()
}

fn reasoning_row(
    ctx: &Ctx,
    node: &TimelineNode,
    text: &SharedText,
    streaming: bool,
    live: bool,
    leading_thought: bool,
    expanded: bool,
) -> AnyElement {
    let colors = ctx.theme.colors;
    let active_streaming = live && streaming;
    let title: &str = if leading_thought {
        if live {
            labels::STEP_FIRST_REQUEST_LIVE
        } else {
            labels::STEP_FIRST_REQUEST_DONE
        }
    } else {
        labels::THINKING
    };
    let summary = if expanded || leading_thought {
        None
    } else {
        labels::reasoning_preview(text, active_streaming)
    };
    let leading = if active_streaming {
        spinner_slot(ctx.theme,
            colors.answer_ink_secondary,
            SpinnerState::Working,
            &format!("reasoning:{}", node.key),
        )
    } else {
        flow_icon(ctx.theme, "answer-thinking", colors.answer_ink_secondary)
    };
    let children = expanded.then(|| {
        capped_scroll(
            ctx,
            &format!("reasoning-body:{}", node.key),
            228.0,
            16.0,
            colors.main_bg,
            div()
                .w_full()
                .pl(px(30.))
                .py(px(4.))
                .min_w(px(0.))
                .child(ctx.markdown_selectable(
                    &format!("{}:reasoning", node.key),
                    text,
                    Some(text.origin()),
                    MarkdownKind::Answer,
                    streaming,
                    format!("{}:", node.key),
                )),
        )
        .into_any_element()
    });
    fold::disclosure_row(
        ctx,
        Disclosure {
            id: node.key.clone(),
            title: title.to_string(),
            title_color: None,
            summary,
            summary_danger: false,
            expanded,
            leading,
            on_toggle: ctx.toggle_row(&node.key),
            children,
        },
    )
    .into_any_element()
}

fn tool_row(ctx: &Ctx, node: &TimelineNode, tool: &ToolPart, expanded: bool) -> AnyElement {
    let colors = ctx.theme.colors;
    let failed = matches!(tool.state, ToolState::Error { .. });
    let running = matches!(
        tool.state,
        ToolState::Running { .. } | ToolState::Streaming { .. }
    );
    let mark = tool::tool_mark(tool);
    let icon_name = if Icon::from_name(&mark).is_some() {
        mark.as_str()
    } else {
        "tool-default"
    };
    let title = if let Some(own) = labels::tool_title(tool, !running) {
        own.to_string()
    } else {
        let action = labels::action_key(&tool.name);
        if action != "call" {
            labels::action_label(action).to_string()
        } else {
            format!("调用 {}", tool::tool_label(&tool.name))
        }
    };
    let memory_row = tool::tool_activity(tool) == timeline::types::ProcessActivity::Memory;
    let summary = if failed {
        tool::tool_error(tool)
    } else if memory_row && expanded {
        None
    } else if memory_row {
        match tool.state.input_view() {
            ToolInput::Object(input) => input
                .get("text")
                .and_then(Value::as_str)
                .map(str::to_string),
            ToolInput::Text(_) => None,
        }
    } else {
        tool::tool_description(tool)
    };
    let leading = if running {
        let state = if matches!(tool.state, ToolState::Streaming { .. }) {
            SpinnerState::Loading
        } else {
            SpinnerState::Working
        };
        spinner_slot(ctx.theme,
            colors.answer_ink_secondary,
            state,
            &format!("tool:{}", node.key),
        )
    } else {
        flow_icon(ctx.theme, icon_name, colors.answer_ink_secondary)
    };
    // 折叠时完全跳过 JSON 格式化、输出预处理与图片/卡片元素构造。
    let children = expanded.then(|| tool_body(ctx, node, tool, failed, memory_row));
    fold::disclosure_row(
        ctx,
        Disclosure {
            id: node.key.clone(),
            title,
            title_color: if failed { Some(colors.danger) } else { None },
            summary,
            summary_danger: failed,
            expanded,
            leading,
            on_toggle: ctx.toggle_row(&node.key),
            children,
        },
    )
    .into_any_element()
}

fn tool_body(
    ctx: &Ctx,
    node: &TimelineNode,
    tool: &ToolPart,
    failed: bool,
    memory_row: bool,
) -> AnyElement {
    if tool::tool_activity(tool) == ProcessActivity::Edit {
        if let Some(card) = edit::edit_card(ctx, &node.key, tool, failed) {
            return card;
        }
        if matches!(tool.state, ToolState::Streaming { .. }) {
            return div().into_any_element();
        }
    }
    let input_text = match tool.state.input_view() {
        ToolInput::Text(input) => input.to_string(),
        ToolInput::Object(input) => serde_json::to_string_pretty(input).unwrap_or_default(),
    };
    let output_text = tool::tool_output(tool)
        .or_else(|| tool::tool_error(tool))
        .unwrap_or_default();
    let images = tool::tool_images(tool);
    let mut body_children: Vec<AnyElement> = Vec::new();
    if !images.is_empty() {
        let nodes: Vec<AnyElement> = images
            .iter()
            .map(|_| tool_image_placeholder(ctx))
            .collect();
        body_children.push(
            div()
                .mt(px(4.))
                .pl(px(30.))
                .flex()
                .flex_col()
                .gap(px(8.))
                .children(nodes)
                .into_any_element(),
        );
    }
    if !failed && memory_row {
        let memory_items = memory::memory_items(tool);
        body_children.push(
            memory::memory_card(ctx, &memory_items, &node.key, Some(tool.version))
                .into_any_element(),
        );
    }
    if failed || (images.is_empty() && !memory_row) {
        body_children.push(io_card(ctx, &node.key, &input_text, &output_text, failed));
    }
    div()
        .flex()
        .flex_col()
        .gap(px(4.))
        .min_w(px(0.))
        .children(body_children)
        .into_any_element()
}

fn tool_image_placeholder(ctx: &Ctx) -> AnyElement {
    let colors = ctx.theme.colors;
    div()
        .w(px(320.))
        .h(px(180.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(12.))
        .border_1()
        .border_color(colors.border_muted)
        .bg(colors.answer_surface)
        .text_size(px(ctx.theme.typography.body_size(12.)))
        .text_color(colors.answer_ink_tertiary)
        .child(labels::IMAGE_UNAVAILABLE)
        .into_any_element()
}

fn io_card(ctx: &Ctx, key: &str, input: &str, output: &str, failed: bool) -> AnyElement {
    let colors = ctx.theme.colors;
    let copy = ctx.copy(output);
    let input_section = div()
        .flex()
        .flex_col()
        .gap(px(4.))
        .min_w(px(0.))
        .child(
            div()
                .text_size(px(ctx.theme.typography.body_size(11.)))
                .line_height(px(ctx.theme.typography.body_size(20.)))
                .text_color(colors.answer_ink_tertiary)
                .child(labels::IO_INPUT),
        )
        .child(pre_text(ctx.theme, input, colors.answer_ink_secondary));
    let mut output_head = div()
        .flex()
        .flex_shrink_0()
        .min_w(px(0.))
        .items_center()
        .justify_between()
        .gap(px(8.))
        .child(
            div()
                .text_size(px(ctx.theme.typography.body_size(11.)))
                .line_height(px(ctx.theme.typography.body_size(20.)))
                .text_color(colors.answer_ink_tertiary)
                .child(labels::IO_OUTPUT),
        );
    if !output.is_empty() {
        output_head = output_head.child(
            div()
                .id(SharedString::from(format!("tool-copy:{key}")))
                .flex()
                .flex_shrink_0()
                .items_center()
                .gap(px(4.))
                .text_size(px(ctx.theme.typography.body_size(11.)))
                .line_height(px(ctx.theme.typography.body_size(20.)))
                .text_color(colors.answer_ink_secondary)
                .on_click(move |ev, window, cx| copy(ev, window, cx))
                .child(Icon::NewOutlineCopy.view(
                    ctx.theme.typography.body_size(12.),
                    colors.answer_ink_secondary,
                ))
                .child(labels::COPY),
        );
    }
    let output_section = capped_scroll(
        ctx,
        &format!("io-output:{key}"),
        150.0,
        16.0,
        colors.answer_surface,
        div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .w_full()
            .min_w(px(0.))
            .child(output_head)
            .child(
                pre_text(ctx.theme,
                    output,
                    if failed {
                        colors.danger
                    } else {
                        colors.answer_ink_secondary
                    },
                )
                .flex_shrink_0(),
            ),
    );
    div()
        .mt(px(4.))
        .pl(px(30.))
        .min_w(px(0.))
        .rounded(px(12.))
        .border_1()
        .border_color(colors.border_muted)
        .bg(colors.answer_surface)
        .px(px(22.))
        .pt(px(10.))
        .pb(px(12.))
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(input_section)
        .child(hairline(colors.border_muted))
        .child(output_section)
        .into_any_element()
}

fn error_row(ctx: &Ctx, text: &str) -> AnyElement {
    let colors = ctx.theme.colors;
    div()
        .flex()
        .min_w(px(0.))
        .items_start()
        .gap(px(8.))
        .rounded(px(12.))
        .border_1()
        .border_color(colors.border_muted)
        .bg(colors.titlebar_bg)
        .px(px(12.))
        .py(px(8.))
        .text_size(px(ctx.theme.typography.body_size(14.)))
        .line_height(px(ctx.theme.typography.body_size(22.)))
        .child(
            div()
                .mt(px(2.))
                .flex_shrink_0()
                .child(Icon::OutlineHexagonalWarning.view(
                    ctx.theme.typography.body_size(18.),
                    colors.danger,
                )),
        )
        .child(
            div()
                .flex()
                .min_w(px(0.))
                .flex_1()
                .flex_col()
                .gap(px(2.))
                .child(
                    div()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(colors.danger)
                        .child(labels::ERROR_TITLE),
                )
                .child(
                    div()
                        .min_w(px(0.))
                        .text_color(colors.answer_ink_secondary)
                        .child(text.to_string()),
                ),
        )
        .into_any_element()
}

fn retry_row(
    ctx: &Ctx,
    node: &TimelineNode,
    attempt: u32,
    text: &str,
    expanded: bool,
) -> AnyElement {
    let colors = ctx.theme.colors;
    let mut row = div()
        .flex()
        .min_w(px(0.))
        .items_center()
        .gap(px(6.))
        .text_size(px(ctx.theme.typography.body_size(14.)))
        .line_height(px(ctx.theme.typography.body_size(20.)))
        .text_color(colors.answer_ink_secondary)
        .child(spinner_slot(ctx.theme,
            colors.answer_ink_secondary,
            SpinnerState::Loading,
            &format!("retry:{}", node.key),
        ))
        .child(
            div()
                .flex_shrink_0()
                .font_weight(FontWeight::MEDIUM)
                .child(format!("正在重试 · 第 {attempt} 次")),
        );
    if !text.is_empty() {
        let toggle = ctx.toggle_row(&node.key);
        row = row.child(
            div()
                .id(SharedString::from(format!("retry-view:{}", node.key)))
                .flex()
                .h(px(20.))
                .items_center()
                .rounded(px(10.))
                .border_1()
                .border_color(colors.border_base)
                .px(px(8.))
                .text_size(px(ctx.theme.typography.body_size(11.)))
                .line_height(px(ctx.theme.typography.body_size(16.)))
                .text_color(colors.answer_ink_secondary)
                .on_click(move |ev, window, cx| toggle(ev, window, cx))
                .child(labels::RETRY_VIEW),
        );
    }
    let mut column = div().flex().flex_col().gap(px(4.)).min_w(px(0.)).child(row);
    if expanded && !text.is_empty() {
        column = column.child(
            div()
                .pl(px(24.))
                .pt(px(4.))
                .child(pre_text(ctx.theme, text, colors.answer_ink_secondary)),
        );
    }
    column.into_any_element()
}

#[allow(clippy::too_many_arguments)]
fn notice_row(
    ctx: &Ctx,
    node: &TimelineNode,
    text: &str,
    detail: Option<&SharedText>,
    notice: Option<NoticeKind>,
    memories: Option<&[SettledMemory]>,
    wake: Option<&WakeReport>,
    expanded: bool,
) -> AnyElement {
    if let Some(wake) = wake {
        return wake_notice_row(ctx, &node.key, wake, text, expanded);
    }
    let colors = ctx.theme.colors;
    let title = match notice {
        Some(NoticeKind::InstructionsUpdated) => labels::INSTRUCTIONS_UPDATED.to_string(),
        Some(NoticeKind::SystemReminder) => labels::SYSTEM_REMINDER.to_string(),
        Some(NoticeKind::Background) => labels::BACKGROUND.to_string(),
        Some(NoticeKind::Memory) => memory::memory_notice_label(memories).to_string(),
        Some(NoticeKind::Context) => labels::CONTEXT_CHANGE.to_string(),
        None => text.to_string(),
    };
    let icon = if notice == Some(NoticeKind::Memory) {
        "answer-memory"
    } else {
        "answer-context"
    };
    let settled: Vec<memory::MemoryItem> = memories
        .unwrap_or(&[])
        .iter()
        .filter_map(memory::memory_item_from_settled)
        .collect();
    if notice == Some(NoticeKind::Memory) && !settled.is_empty() {
        return fold::disclosure_row(
            ctx,
            Disclosure {
                id: node.key.clone(),
                title,
                title_color: None,
                summary: None,
                summary_danger: false,
                expanded,
                leading: flow_icon(ctx.theme, icon, colors.answer_ink_secondary),
                on_toggle: ctx.toggle_row(&node.key),
                children: expanded.then(|| {
                    memory::memory_card(ctx, &settled, &node.key, None).into_any_element()
                }),
            },
        )
        .into_any_element();
    }
    if detail.is_none() || (notice == Some(NoticeKind::Memory) && settled.is_empty()) {
        return div()
            .flex()
            .min_w(px(0.))
            .items_center()
            .gap(px(6.))
            .text_size(px(ctx.theme.typography.body_size(14.)))
            .line_height(px(ctx.theme.typography.body_size(24.)))
            .text_color(colors.answer_ink_tertiary)
            .child(flow_icon(ctx.theme, icon, colors.answer_ink_tertiary))
            .child(div().min_w(px(0.)).truncate().child(title))
            .into_any_element();
    }
    let Some(detail) = detail else {
        return div().into_any_element();
    };
    let children = expanded.then(|| {
        div()
            .pl(px(30.))
            .py(px(4.))
            .child(ctx.markdown_selectable(
                &format!("{}:detail", node.key),
                detail,
                Some(detail.origin()),
                MarkdownKind::Answer,
                false,
                format!("{}:detail", node.key),
            ))
            .into_any_element()
    });
    fold::disclosure_row(
        ctx,
        Disclosure {
            id: node.key.clone(),
            title,
            title_color: None,
            summary: None,
            summary_danger: false,
            expanded,
            leading: flow_icon(ctx.theme, icon, colors.answer_ink_secondary),
            on_toggle: ctx.toggle_row(&node.key),
            children,
        },
    )
    .into_any_element()
}

fn wake_notice_row(
    ctx: &Ctx,
    node_key: &str,
    wake: &WakeReport,
    text: &str,
    expanded: bool,
) -> AnyElement {
    let colors = ctx.theme.colors;
    let failed = wake.outcome == WakeOutcome::Error;
    let cancelled = wake.outcome == WakeOutcome::Cancelled;
    let title = match (wake.source, wake.outcome) {
        (WakeSource::Shell, WakeOutcome::Error) => labels::WAKE_SHELL_FAILED,
        (WakeSource::Shell, WakeOutcome::Cancelled) => labels::WAKE_SHELL_CANCELLED,
        (WakeSource::Shell, WakeOutcome::Completed) => labels::WAKE_SHELL,
        (WakeSource::Subagent, WakeOutcome::Error) => labels::WAKE_SUBAGENT_FAILED,
        (WakeSource::Subagent, WakeOutcome::Cancelled) => labels::WAKE_SUBAGENT_CANCELLED,
        (WakeSource::Subagent, WakeOutcome::Completed) => labels::WAKE_SUBAGENT,
    };
    let title_color = if failed {
        Some(colors.danger)
    } else if cancelled {
        Some(colors.warning)
    } else {
        None
    };
    let icon = match wake.source {
        WakeSource::Shell => "answer-console",
        WakeSource::Subagent => "answer-subagent",
    };
    let children = expanded.then(|| {
        let mut body = div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .pl(px(24.))
            .mt(px(4.))
            .pt(px(8.))
            .min_w(px(0.))
            .child(hairline(colors.border_muted));
        if let Some(command) = wake.command.as_deref() {
            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(
                        div()
                            .text_size(px(ctx.theme.typography.body_size(11.)))
                            .line_height(px(ctx.theme.typography.body_size(20.)))
                            .text_color(colors.answer_ink_tertiary)
                            .child(labels::IO_INPUT),
                    )
                    .child(pre_text(ctx.theme, command, colors.answer_ink_secondary)),
            );
            body = body.child(hairline(colors.border_muted));
        }
        body = body.child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(
                    div()
                        .text_size(px(ctx.theme.typography.body_size(11.)))
                        .line_height(px(ctx.theme.typography.body_size(20.)))
                        .text_color(colors.answer_ink_tertiary)
                        .child(labels::IO_OUTPUT),
                )
                .child(pre_text(ctx.theme,
                    &wake.output,
                    if failed {
                        colors.danger
                    } else {
                        colors.answer_ink_secondary
                    },
                )),
        );
        body.into_any_element()
    });
    let disclosure = fold::disclosure_row(
        ctx,
        Disclosure {
            id: node_key.to_string(),
            title: title.to_string(),
            title_color,
            summary: Some(text.to_string()),
            summary_danger: failed,
            expanded,
            leading: flow_icon(ctx.theme, icon, colors.answer_ink_secondary),
            on_toggle: ctx.toggle_row(node_key),
            children,
        },
    );
    div()
        .w_full()
        .min_w(px(0.))
        .rounded(px(16.))
        .border_1()
        .border_color(colors.border_base)
        .bg(colors.answer_surface)
        .px(px(20.))
        .py(px(12.))
        .child(disclosure)
        .into_any_element()
}

fn context_row(
    ctx: &Ctx,
    node: &TimelineNode,
    sources: &[ContextSource],
    change: ContextChange,
    expanded: bool,
) -> AnyElement {
    let colors = ctx.theme.colors;
    let describe = |key: &str| -> (String, &'static str) {
        match labels::context_block(key) {
            Some((label, icon)) => (label.to_string(), icon),
            None => (labels::untitled_source(key), labels::CONTEXT_FALLBACK_ICON),
        }
    };
    let title = if change == ContextChange::Inject {
        labels::CONTEXT_INJECT
    } else {
        labels::CONTEXT_CHANGE
    };
    let summary = if expanded {
        None
    } else {
        Some(
            sources
                .iter()
                .map(|source| describe(&source.key).0)
                .collect::<Vec<_>>()
                .join(labels::STEP_COMMA),
        )
    };
    let children = expanded.then(|| {
        let mut entries: Vec<AnyElement> = Vec::new();
        for source in sources {
            let (label, icon) = describe(&source.key);
            if let Some(items) = source.items.as_ref().filter(|items| !items.is_empty()) {
                for (index, item) in items.iter().enumerate() {
                    let key = format!("{}:context:{}:{}", node.key, source.key, index);
                    entries.push(context_entry(
                        ctx,
                        &key,
                        &item.name,
                        icon,
                        item.chars,
                        item.text.as_ref(),
                    ));
                }
            } else {
                let key = format!("{}:context:{}", node.key, source.key);
                entries.push(context_entry(
                    ctx,
                    &key,
                    &label,
                    icon,
                    source.chars,
                    source.text.as_ref(),
                ));
            }
        }
        tree(entries, 16.0, colors.answer_guide)
            .py(px(4.))
            .into_any_element()
    });
    fold::disclosure_row(
        ctx,
        Disclosure {
            id: node.key.clone(),
            title: title.to_string(),
            title_color: None,
            summary,
            summary_danger: false,
            expanded,
            leading: flow_icon(ctx.theme, "answer-context", colors.answer_ink_secondary),
            on_toggle: ctx.toggle_row(&node.key),
            children,
        },
    )
    .into_any_element()
}

fn format_chars(chars: f64) -> String {
    if chars.fract() == 0.0 {
        format!("{} 字符", chars as i64)
    } else {
        format!("{chars} 字符")
    }
}

fn context_entry(
    ctx: &Ctx,
    key: &str,
    title: &str,
    icon: &str,
    chars: f64,
    text: Option<&SharedText>,
) -> AnyElement {
    let colors = ctx.theme.colors;
    let chars_text = format_chars(chars);
    match text {
        Some(text) => {
            let open = ctx.open_rows.contains(key);
            let children = open.then(|| {
                if labels::has_markdown_syntax(text) {
                    div()
                        .pl(px(30.))
                        .py(px(4.))
                        .child(ctx.markdown_selectable(
                            &format!("{key}:text"),
                            text,
                            Some(text.origin()),
                            MarkdownKind::Answer,
                            false,
                            format!("{key}:text"),
                        ))
                        .into_any_element()
                } else {
                    div()
                        .pl(px(30.))
                        .py(px(4.))
                        .child(pre_text(ctx.theme, text, colors.answer_ink_secondary))
                        .into_any_element()
                }
            });
            fold::disclosure_row(
                ctx,
                Disclosure {
                    id: key.to_string(),
                    title: title.to_string(),
                    title_color: None,
                    summary: Some(chars_text),
                    summary_danger: false,
                    expanded: open,
                    leading: flow_icon(ctx.theme, icon, colors.answer_ink_secondary),
                    on_toggle: ctx.toggle_row(key),
                    children,
                },
            )
            .into_any_element()
        }
        None => div()
            .flex()
            .min_w(px(0.))
            .items_center()
            .gap(px(6.))
            .text_size(px(ctx.theme.typography.body_size(14.)))
            .line_height(px(ctx.theme.typography.body_size(20.)))
            .text_color(colors.answer_ink_secondary)
            .child(flow_icon(ctx.theme, icon, colors.answer_ink_secondary))
            .child(
                div()
                    .min_w(px(0.))
                    .flex_1()
                    .truncate()
                    .child(title.to_string()),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .text_color(colors.answer_ink_tertiary)
                    .child(chars_text),
            )
            .into_any_element(),
    }
}
