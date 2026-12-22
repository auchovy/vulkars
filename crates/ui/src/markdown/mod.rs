// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! Markdown 解析与 GPUI 渲染（对应 `packages/session-ui/src/components/markdown`）。
//!
//! 样式对齐 `markdown.css` 与 `answer.css` 的 `.answer-markdown` /
//! `.answer-input-markdown`。GPUI 侧不依赖外部 Markdown crate，解析器手写，
//! 只覆盖会话与提示词实际会出现的语法。

mod ast;
mod block;
mod cache;
mod inline;
mod render;
mod rich;
mod text;

use gpui::{AnyElement, SharedString, div, prelude::*, px};

use crate::widgets::SelectionHandle;
use theme::Theme;

/// 行内嵌套与块级嵌套的递归上限，防止恶意深嵌套耗尽调用栈。
const MAX_INLINE_DEPTH: usize = 16;
const MAX_BLOCK_DEPTH: usize = 32;

/// 渲染场景，决定字号与间距的归属规则。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MarkdownKind {
    /// assistant 回答正文（`.answer-markdown`）
    Answer,
    /// 用户提示气泡（`.answer-input-markdown`）
    Input,
}

/// 把 Markdown 文本渲染为块级元素；宽度撑满父容器。
pub fn render(theme: &Theme, text: &str, kind: MarkdownKind) -> AnyElement {
    render_with_selection(theme, text, kind, None)
}

/// 渲染带文本选择能力的 Markdown；块 id 以 `block_prefix` 开头，用于跨块选区。
pub fn render_selectable(
    theme: &Theme,
    text: &str,
    kind: MarkdownKind,
    selection: &SelectionHandle,
    block_prefix: impl Into<SharedString>,
) -> AnyElement {
    render_with_selection(
        theme,
        text,
        kind,
        Some(render::SelectionBinding {
            handle: selection.clone(),
            prefix: block_prefix.into(),
        }),
    )
}

fn render_with_selection(
    theme: &Theme,
    text: &str,
    kind: MarkdownKind,
    selection: Option<render::SelectionBinding>,
) -> AnyElement {
    let cached = cache::get(text);
    // 回答正文用 answer-ink；输入气泡继承 user-message-text 的 text-base。
    let ink = match kind {
        MarkdownKind::Answer => theme.colors.answer_ink,
        MarkdownKind::Input => theme.colors.text_base,
    };
    let fonts = rich::Fonts::new(theme);
    let ctx = render::RenderCtx {
        kind,
        ink,
        in_list: false,
        ul_depth: 0,
        fonts: &fonts,
        layouts: Some(&cached.layouts),
        selection,
    };
    div()
        .w_full()
        .min_w(px(0.))
        .flex()
        .flex_col()
        .font(fonts.sans.clone())
        .text_size(px(theme.typography.base_size))
        .line_height(px(theme.typography.base_line_height))
        .text_color(ctx.ink)
        .children(render::render_blocks(theme, &cached.blocks, &ctx))
        .into_any_element()
}
