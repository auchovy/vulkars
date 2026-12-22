// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 窗口化 Markdown 解析与 GPUI 渲染（对应 `packages/session-ui/src/components/markdown`）。
//!
//! 文档按块增量扫描并冻结已完成的前缀；渲染按块范围取源切片解析，
//! 已冻结块的解析结果按内容指纹进入字节配额 LRU，流式尾部不写缓存。
//! 样式对齐 `markdown.css` 与 `answer.css` 的 `.answer-markdown` /
//! `.answer-input-markdown`。GPUI 侧不依赖外部 Markdown crate，解析器手写，
//! 只覆盖会话与提示词实际会出现的语法。

mod ast;
mod block;
mod cache;
mod doc;
mod inline;
mod render;
mod rich;
mod text;

use gpui::{AnyElement, Rgba, SharedString, div, prelude::*, px};

pub use doc::{MarkdownDoc, MarkdownDocs};
use theme::Theme;

use crate::widgets::SelectionHandle;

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
    let doc = MarkdownDoc::new();
    doc.sync(text, None, false);
    render_doc(theme, &doc, text, kind)
}

/// 渲染带文本选择能力的 Markdown；块 id 以 `block_prefix` 开头，用于跨块选区。
pub fn render_selectable(
    theme: &Theme,
    text: &str,
    kind: MarkdownKind,
    selection: &SelectionHandle,
    block_prefix: impl Into<SharedString>,
) -> AnyElement {
    let doc = MarkdownDoc::new();
    doc.sync(text, None, false);
    render_doc_selectable(theme, &doc, text, kind, selection, block_prefix)
}

/// 用已同步的文档渲染全部块；调用方按稳定键持有文档，跨帧不重复扫描。
pub fn render_doc(
    theme: &Theme,
    doc: &MarkdownDoc,
    text: &str,
    kind: MarkdownKind,
) -> AnyElement {
    let count = doc.block_count();
    let mut children = Vec::with_capacity(count);
    for index in 0..count {
        children.push(render_doc_block(theme, doc, text, index, kind, None));
    }
    div()
        .w_full()
        .min_w(px(0.))
        .flex()
        .flex_col()
        .children(children)
        .into_any_element()
}

/// 用已同步的文档渲染全部可选块。
pub fn render_doc_selectable(
    theme: &Theme,
    doc: &MarkdownDoc,
    text: &str,
    kind: MarkdownKind,
    selection: &SelectionHandle,
    block_prefix: impl Into<SharedString>,
) -> AnyElement {
    let prefix = block_prefix.into();
    let count = doc.block_count();
    let mut children = Vec::with_capacity(count);
    for index in 0..count {
        children.push(render_doc_block(
            theme,
            doc,
            text,
            index,
            kind,
            Some((selection, prefix.clone())),
        ));
    }
    div()
        .w_full()
        .min_w(px(0.))
        .flex()
        .flex_col()
        .children(children)
        .into_any_element()
}

/// 仅渲染文档中的单个顶层块；虚拟列表据此只构建视口内的块。
pub fn render_doc_block(
    theme: &Theme,
    doc: &MarkdownDoc,
    text: &str,
    block_index: usize,
    kind: MarkdownKind,
    selection: Option<(&SelectionHandle, SharedString)>,
) -> AnyElement {
    let Some(span) = doc.block(block_index) else {
        return div().into_any_element();
    };
    let Some(slice) = text.get(span.range.clone()) else {
        return div().into_any_element();
    };
    let mt = if block_index == 0 {
        0.
    } else {
        doc.block_kind(block_index - 1)
            .map(|prev| render::block_gap_kind(prev, span.kind, kind))
            .unwrap_or(0.)
    };
    let ink = ink(theme, kind);
    let fonts = rich::Fonts::new(theme);
    let binding = selection.map(|(handle, prefix)| render::SelectionBinding {
        handle: handle.clone(),
        prefix,
    });
    let children = if let Some(key) = span
        .key
        .filter(|_| slice.len() <= cache::MAX_BLOCK_BYTES)
    {
        let cached = cache::get(slice, key);
        let ctx = render::RenderCtx {
            kind,
            ink,
            in_list: false,
            ul_depth: 0,
            fonts: &fonts,
            layouts: Some(&cached.layouts),
            selection: binding,
        };
        render_parsed(theme, &cached.blocks, &ctx, block_index, mt, kind)
    } else {
        let blocks = block::parse_blocks(slice);
        let ctx = render::RenderCtx {
            kind,
            ink,
            in_list: false,
            ul_depth: 0,
            fonts: &fonts,
            layouts: None,
            selection: binding,
        };
        render_parsed(theme, &blocks, &ctx, block_index, mt, kind)
    };
    let root = div()
        .w_full()
        .min_w(px(0.))
        .flex()
        .flex_col()
        .font(fonts.sans.clone())
        .text_size(px(theme.typography.base_size))
        .line_height(px(theme.typography.base_line_height))
        .text_color(ink);
    root.children(children).into_any_element()
}

fn render_parsed(
    theme: &Theme,
    blocks: &[ast::Block<'_>],
    ctx: &render::RenderCtx<'_>,
    block_index: usize,
    mt: f32,
    kind: MarkdownKind,
) -> Vec<AnyElement> {
    blocks
        .iter()
        .enumerate()
        .map(|(sub, block)| {
            let margin = if sub == 0 {
                mt
            } else {
                render::block_gap_kind(blocks[sub - 1].kind(), block.kind(), kind)
            };
            render::render_single_block(theme, block, ctx, margin, block_index, sub)
        })
        .collect()
}

fn ink(theme: &Theme, kind: MarkdownKind) -> Rgba {
    match kind {
        MarkdownKind::Answer => theme.colors.answer_ink,
        MarkdownKind::Input => theme.colors.text_base,
    }
}
