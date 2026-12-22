// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 记忆卡片的字段解析与渲染。
//!
//! 对应 `packages/session-ui/src/answer/memory-items.ts` 与 `memory-card.tsx`。

use gpui::{AnyElement, Div, FontWeight, div, prelude::*, px};
use serde_json::Value;
use timeline::message::ToolPart;
use timeline::shared::SharedText;
use timeline::tool::ToolInput;
use timeline::types::SettledMemory;
use ui::markdown::MarkdownKind;

use super::Ctx;
use super::labels;

/// 一行工具或通知里展示的单条记忆。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MemoryItem {
    pub text: SharedText,
    pub tags: Vec<String>,
    pub scope: Option<String>,
    pub triggers: Vec<String>,
}

fn strings(value: Option<&Value>) -> Vec<String> {
    value
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

fn own_str(value: Option<&Value>) -> Option<String> {
    value
        .and_then(Value::as_str)
        .filter(|text| !text.trim().is_empty())
        .map(str::to_string)
}

/// 从任意 JSON 值解析一条记忆；缺少正文时视为墓碑或无效项。
fn memory_item(value: &Value) -> Option<MemoryItem> {
    let fields = value.as_object()?;
    let text = own_str(fields.get("text"))?;
    let tags = strings(fields.get("tags"));
    let scope = own_str(fields.get("scope"));
    let mut triggers = Vec::new();
    if let Some(single) = own_str(fields.get("trigger")) {
        triggers.push(single);
    }
    triggers.extend(strings(fields.get("triggers")));
    triggers.extend(strings(fields.get("topic")));
    Some(MemoryItem {
        text: SharedText::from(text),
        tags,
        scope,
        triggers,
    })
}

/// 从结算记忆解析一条记忆。
pub(crate) fn memory_item_from_settled(settled: &SettledMemory) -> Option<MemoryItem> {
    let text = settled
        .text
        .as_ref()
        .filter(|text| !text.trim().is_empty())?
        .clone();
    Some(MemoryItem {
        text,
        tags: settled.tags.clone().unwrap_or_default(),
        scope: settled
            .scope
            .clone()
            .filter(|scope| !scope.trim().is_empty()),
        triggers: settled.topic.clone().unwrap_or_default(),
    })
}

/// 工具调用写入或读取的记忆。
pub(crate) fn memory_items(tool: &ToolPart) -> Vec<MemoryItem> {
    let input = match tool.state.input_view() {
        ToolInput::Object(map) => Some(Value::Object(map.clone())),
        ToolInput::Text(_) => None,
    };
    let output = tool
        .state
        .metadata()
        .and_then(|metadata| metadata.get("output"));
    match tool.name.as_str() {
        "memory_save" => input.as_ref().and_then(memory_item).into_iter().collect(),
        "memory_update" => output
            .and_then(|output| output.get("entry"))
            .and_then(memory_item)
            .or_else(|| input.as_ref().and_then(memory_item))
            .into_iter()
            .collect(),
        "memory_list" | "memory_search" => output
            .and_then(|output| output.get("entries"))
            .and_then(Value::as_array)
            .map(|entries| entries.iter().filter_map(memory_item).collect())
            .unwrap_or_default(),
        _ => Vec::new(),
    }
}

/// 结算记忆通知的标题：加载了哪些范围或移除了记忆。
pub(crate) fn memory_notice_label(memories: Option<&[SettledMemory]>) -> &'static str {
    let values = memories.unwrap_or(&[]);
    let all_removed = !values.is_empty()
        && values
            .iter()
            .all(|value| value.hash.as_deref() == Some("removed"));
    if all_removed {
        return labels::MEMORY_REMOVED;
    }
    let mut project = false;
    let mut global = false;
    for value in values {
        match value.scope.as_deref() {
            Some("project") => project = true,
            Some("global") => global = true,
            _ => {}
        }
    }
    match (project, global) {
        (true, true) => labels::MEMORY_BOTH,
        (true, false) => labels::MEMORY_PROJECT,
        (false, true) => labels::MEMORY_GLOBAL,
        _ => labels::MEMORY_LOADED,
    }
}

/// 记忆卡片：范围、触发词、正文与标签。
///
/// `revision` 是条目内容的稳定修订号；工具记忆每次渲染都会重新解析
/// JSON，需要由工具版本号提供稳定身份，避免文档每帧被重置。
pub(crate) fn memory_card(
    ctx: &Ctx,
    items: &[MemoryItem],
    cache_key: &str,
    revision: Option<u64>,
) -> Div {
    let colors = ctx.theme.colors;
    let mut section = div()
        .w_full()
        .min_w(px(0.))
        .mt(px(4.))
        .pl(px(30.))
        .flex()
        .flex_col()
        .gap(px(8.));
    if items.is_empty() {
        section = section.child(
            div()
                .text_size(px(ctx.theme.typography.body_size(12.)))
                .text_color(colors.answer_ink_tertiary)
                .child(labels::MEMORY_EMPTY),
        );
    }
    for (index, entry) in items.iter().enumerate() {
        let scope = if entry.scope.as_deref() == Some("global") {
            labels::MEMORY_SCOPE_GLOBAL
        } else {
            labels::MEMORY_SCOPE_PROJECT
        };
        let mut head = div().flex().flex_wrap().items_center().gap(px(8.)).child(
            div()
                .text_size(px(ctx.theme.typography.body_size(12.)))
                .font_weight(FontWeight::MEDIUM)
                .text_color(colors.answer_ink_secondary)
                .child(scope),
        );
        if !entry.triggers.is_empty() {
            let triggers: Vec<AnyElement> = entry
                .triggers
                .iter()
                .map(|trigger| {
                    div()
                        .px(px(6.))
                        .py(px(1.))
                        .rounded(px(4.))
                        .bg(colors.raised_bg)
                        .text_size(px(ctx.theme.typography.body_size(11.)))
                        .text_color(colors.answer_ink_secondary)
                        .child(trigger.clone())
                        .into_any_element()
                })
                .collect();
            head = head.child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(4.))
                    .child(
                        div()
                            .text_size(px(ctx.theme.typography.body_size(11.)))
                            .text_color(colors.answer_ink_tertiary)
                            .child(labels::MEMORY_TRIGGER),
                    )
                    .children(triggers),
            );
        }
        let mut article = div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .min_w(px(0.))
            .child(head)
            .child(ctx.markdown(
                &format!("{cache_key}:memory:{index}"),
                &entry.text,
                revision.or(Some(entry.text.origin())),
                MarkdownKind::Answer,
                false,
            ));
        if !entry.tags.is_empty() {
            let tags: Vec<AnyElement> = entry
                .tags
                .iter()
                .map(|tag| {
                    div()
                        .px(px(6.))
                        .py(px(1.))
                        .rounded(px(4.))
                        .text_size(px(ctx.theme.typography.body_size(11.)))
                        .text_color(colors.answer_ink_tertiary)
                        .child(format!("#{tag}"))
                        .into_any_element()
                })
                .collect();
            article = article.child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(6.))
                    .children(tags),
            );
        }
        section = section.child(article);
    }
    section
}
