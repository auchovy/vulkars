// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 块级节点到 GPUI 元素的渲染，以及块之间的纵向间距规则。

use gpui::{AnyElement, Div, FontWeight, Rgba, SharedString, TextAlign, div, prelude::*, px};

use super::MarkdownKind;
use super::ast::{Alignment, Block, BlockKind, Inline};
use super::rich::{Fonts, InlineBase, LayoutCache, render_rich_text};
use crate::widgets::{SelectableText, SelectionHandle};
use theme::Theme;

#[derive(Clone)]
pub(super) struct SelectionBinding {
    pub(super) handle: SelectionHandle,
    pub(super) prefix: SharedString,
}

#[derive(Clone)]
pub(super) struct RenderCtx<'a> {
    pub(super) kind: MarkdownKind,
    pub(super) ink: Rgba,
    pub(super) in_list: bool,
    pub(super) ul_depth: usize,
    pub(super) fonts: &'a Fonts,
    pub(super) layouts: Option<&'a LayoutCache>,
    pub(super) selection: Option<SelectionBinding>,
}

pub(super) fn render_blocks<'a>(
    theme: &Theme,
    blocks: &[Block<'a>],
    ctx: &RenderCtx<'_>,
) -> Vec<AnyElement> {
    blocks
        .iter()
        .enumerate()
        .map(|(index, block)| {
            let mt = match index.checked_sub(1).map(|prev| &blocks[prev]) {
                Some(prev) => block_gap_kind(prev.kind(), block.kind(), ctx.kind),
                None => 0.,
            };
            let path = ctx
                .selection
                .as_ref()
                .map(|selection| SharedString::from(format!("{}/{}", selection.prefix, index)));
            render_block(theme, block, ctx, mt, &path)
        })
        .collect()
}

/// 渲染单个顶层块；`block_index` 与 `sub` 保证选区块 id 唯一且与窗口化前一致。
pub(super) fn render_single_block<'a>(
    theme: &Theme,
    block: &Block<'a>,
    ctx: &RenderCtx<'_>,
    mt: f32,
    block_index: usize,
    sub: usize,
) -> AnyElement {
    let path = ctx.selection.as_ref().map(|selection| {
        if sub == 0 {
            SharedString::from(format!("{}/{}", selection.prefix, block_index))
        } else {
            SharedString::from(format!("{}/{}/s{}", selection.prefix, block_index, sub))
        }
    });
    render_block(theme, block, ctx, mt, &path)
}

fn select_target<'a>(
    ctx: &'a RenderCtx<'_>,
    path: &Option<SharedString>,
) -> Option<(&'a SelectionHandle, SharedString)> {
    let selection = ctx.selection.as_ref()?;
    let path = path.as_ref()?;
    Some((&selection.handle, path.clone()))
}

fn scoped_selection(ctx: &RenderCtx<'_>, path: &Option<SharedString>) -> Option<SelectionBinding> {
    let selection = ctx.selection.as_ref()?;
    let path = path.as_ref()?;
    Some(SelectionBinding {
        handle: selection.handle.clone(),
        prefix: path.clone(),
    })
}

fn render_block<'a>(
    theme: &Theme,
    block: &Block<'a>,
    ctx: &RenderCtx<'_>,
    mt: f32,
    path: &Option<SharedString>,
) -> AnyElement {
    match block {
        Block::Paragraph(inlines) => render_rich_text(
            theme,
            inlines,
            InlineBase {
                color: ctx.ink,
                weight: FontWeight::NORMAL,
            },
            ctx.fonts,
            ctx.layouts,
            ctx.kind,
            theme.typography.base_size,
            theme.typography.base_line_height,
            select_target(ctx, path),
        )
        .mt(px(mt))
        .into_any_element(),
        Block::Heading { level, inlines } => render_heading(theme, *level, inlines, ctx, mt, path),
        Block::CodeBlock { code, .. } => render_code_block(theme, code.as_ref(), ctx, mt, path),
        Block::List {
            ordered,
            start,
            items,
        } => render_list(theme, *ordered, *start, items, ctx, mt, path),
        Block::Quote(blocks) => render_quote(theme, blocks, ctx, mt, path),
        Block::Rule => div()
            .w_full()
            .mt(px(mt))
            .h(px(1.))
            .bg(theme.colors.border_muted)
            .into_any_element(),
        Block::Table {
            alignments,
            headers,
            rows,
        } => render_table(theme, alignments, headers, rows, ctx, mt, path),
    }
}

fn render_heading<'a>(
    theme: &Theme,
    level: u8,
    inlines: &[Inline<'a>],
    ctx: &RenderCtx<'_>,
    mt: f32,
    path: &Option<SharedString>,
) -> AnyElement {
    let (size, line_height, weight, color) = match level {
        1 => (
            theme.typography.body_size(20.),
            theme.typography.body_size(28.),
            FontWeight::SEMIBOLD,
            theme.colors.text_base,
        ),
        2 => (
            theme.typography.body_size(18.),
            theme.typography.body_size(24.),
            FontWeight::SEMIBOLD,
            theme.colors.text_base,
        ),
        3 => (
            theme.typography.body_size(16.),
            theme.typography.body_size(24.),
            FontWeight::SEMIBOLD,
            theme.colors.text_base,
        ),
        _ => (
            theme.typography.base_size,
            theme.typography.body_size(24.),
            FontWeight::MEDIUM,
            theme.colors.text_secondary,
        ),
    };
    render_rich_text(
        theme,
        inlines,
        InlineBase { color, weight },
        ctx.fonts,
        ctx.layouts,
        ctx.kind,
        size,
        line_height,
        select_target(ctx, path),
    )
    .mt(px(mt))
    .into_any_element()
}

fn render_code_block(
    theme: &Theme,
    code: &str,
    ctx: &RenderCtx<'_>,
    mt: f32,
    path: &Option<SharedString>,
) -> AnyElement {
    // Input 气泡内的代码块在浅色下取页面底色、深色下取最深层底色（answer.css 覆写）。
    let bg = match ctx.kind {
        MarkdownKind::Answer => theme.colors.code_block_bg,
        MarkdownKind::Input if theme.is_dark => theme.colors.sidebar_bg,
        MarkdownKind::Input => theme.colors.main_bg,
    };
    let body = div()
        .w_full()
        .min_w(px(0.))
        .font(ctx.fonts.mono.clone())
        .text_size(px(theme.typography.body_size(13.)))
        .line_height(px(theme.typography.body_size(20.)))
        .text_color(theme.colors.code_ink)
        .whitespace_normal();
    let body = match select_target(ctx, path) {
        Some((selection, block_id)) => body.child(SelectableText::new(
            block_id,
            code.to_owned(),
            selection.clone(),
            theme.colors.quote_highlight_bg,
        )),
        None => body.child(code.to_owned()),
    };
    // 浅色用 1px 实线代替 CSS 的 inset hairline 外环，内边距减 1 保持总内缩 12px。
    let (pad, border) = if theme.is_dark {
        (12., false)
    } else {
        (11., true)
    };
    let mut boxed = div()
        .w_full()
        .min_w(px(0.))
        .mt(px(mt))
        .rounded(px(12.))
        .bg(bg)
        .p(px(pad))
        .child(body);
    if border {
        boxed = boxed.border_1().border_color(theme.colors.border_muted);
    }
    boxed.into_any_element()
}

fn render_list<'a>(
    theme: &Theme,
    ordered: bool,
    start: u64,
    items: &[Vec<Block<'a>>],
    ctx: &RenderCtx<'_>,
    mt: f32,
    path: &Option<SharedString>,
) -> AnyElement {
    let indent = if ctx.in_list {
        if ordered { 28. } else { 16. }
    } else {
        18.
    };
    let mut list = div()
        .w_full()
        .min_w(px(0.))
        .mt(px(mt))
        .flex()
        .flex_col()
        .gap(px(8.));
    for (index, item_blocks) in items.iter().enumerate() {
        let marker = div()
            .w(px(indent))
            .flex_shrink_0()
            .flex()
            .justify_end()
            .pr(px(4.))
            .whitespace_nowrap()
            .text_size(px(theme.typography.base_size))
            .line_height(px(theme.typography.base_line_height))
            .text_color(theme.colors.text_secondary);
        let marker = if ordered {
            marker.child(format!("{}.", start + index as u64))
        } else {
            marker.child(bullet(ctx.ul_depth))
        };
        let item_ctx = RenderCtx {
            in_list: true,
            ul_depth: if ordered {
                ctx.ul_depth
            } else {
                ctx.ul_depth + 1
            },
            ..ctx.clone()
        };
        let mut content = div().flex_1().min_w(px(0.)).flex().flex_col();
        for (block_index, block) in item_blocks.iter().enumerate() {
            let prev = block_index.checked_sub(1).map(|prev| &item_blocks[prev]);
            let gap = match prev {
                Some(prev) => item_block_gap(prev, block, item_ctx.kind),
                None => 0.,
            };
            let child_path = path
                .as_ref()
                .map(|path| SharedString::from(format!("{path}/i{index}b{block_index}")));
            content = content.child(render_block(theme, block, &item_ctx, gap, &child_path));
        }
        list = list.child(
            div()
                .flex()
                .flex_row()
                .items_start()
                .w_full()
                .min_w(px(0.))
                .child(marker)
                .child(content),
        );
    }
    list.into_any_element()
}

fn bullet(depth: usize) -> &'static str {
    match depth % 3 {
        0 => "•",
        1 => "◦",
        _ => "▪",
    }
}

fn render_quote<'a>(
    theme: &Theme,
    blocks: &[Block<'a>],
    ctx: &RenderCtx<'_>,
    mt: f32,
    path: &Option<SharedString>,
) -> AnyElement {
    let quote_ctx = RenderCtx {
        ink: theme.colors.text_secondary,
        selection: scoped_selection(ctx, path),
        ..ctx.clone()
    };
    div()
        .w_full()
        .min_w(px(0.))
        .mt(px(mt))
        .flex()
        .flex_col()
        .border_l(px(3.))
        .border_color(theme.colors.border_base)
        .pl(px(8.))
        .text_color(theme.colors.text_secondary)
        .children(render_blocks(theme, blocks, &quote_ctx))
        .into_any_element()
}

fn render_table<'a>(
    theme: &Theme,
    alignments: &[Alignment],
    headers: &[Vec<Inline<'a>>],
    rows: &[Vec<Vec<Inline<'a>>>],
    ctx: &RenderCtx<'_>,
    mt: f32,
    path: &Option<SharedString>,
) -> AnyElement {
    let columns = headers.len().max(1);
    let border = theme.colors.border_base;
    let mut table = div()
        .w_full()
        .min_w(px(0.))
        .mt(px(mt))
        .flex()
        .flex_col()
        .border_t_1()
        .border_l_1()
        .border_color(border);
    table = table.child(table_row(
        theme, headers, alignments, columns, ctx, true, 0, path,
    ));
    let mut body = div().w_full().min_w(px(0.)).flex().flex_col();
    for (index, row) in rows.iter().enumerate() {
        body = body.child(
            table_row(theme, row, alignments, columns, ctx, false, index + 1, path)
                .when(index % 2 == 1, |el| el.bg(theme.colors.titlebar_bg)),
        );
    }
    table = table.child(body);
    table.into_any_element()
}

fn table_row<'a>(
    theme: &Theme,
    cells: &[Vec<Inline<'a>>],
    alignments: &[Alignment],
    columns: usize,
    ctx: &RenderCtx<'_>,
    header: bool,
    row_index: usize,
    path: &Option<SharedString>,
) -> Div {
    let mut row = div().w_full().min_w(px(0.)).flex().flex_row();
    if header {
        row = row.bg(theme.colors.titlebar_bg);
    }
    for column in 0..columns {
        let alignment = alignments.get(column).copied().unwrap_or(Alignment::Left);
        let inlines = cells.get(column).map(Vec::as_slice).unwrap_or(&[]);
        let base = InlineBase {
            color: theme.colors.text_base,
            weight: if header {
                FontWeight::SEMIBOLD
            } else {
                FontWeight::NORMAL
            },
        };
        let select = match (&ctx.selection, path) {
            (Some(selection), Some(path)) => Some((
                &selection.handle,
                SharedString::from(format!("{path}/r{row_index}c{column}")),
            )),
            _ => None,
        };
        let content = render_rich_text(
            theme,
            inlines,
            base,
            ctx.fonts,
            ctx.layouts,
            MarkdownKind::Answer,
            theme.typography.base_size,
            theme.typography.body_size(20.),
            select,
        );
        row = row.child(
            div()
                .flex_1()
                .min_w(px(0.))
                .px(px(12.))
                .py(px(8.))
                .border_r_1()
                .border_b_1()
                .border_color(theme.colors.border_base)
                .text_align(match alignment {
                    Alignment::Left => TextAlign::Left,
                    Alignment::Center => TextAlign::Center,
                    Alignment::Right => TextAlign::Right,
                })
                .child(content),
        );
    }
    row
}

pub(super) fn block_gap_kind(prev: BlockKind, next: BlockKind, kind: MarkdownKind) -> f32 {
    if kind == MarkdownKind::Input {
        let top = if matches!(next, BlockKind::Heading(_)) {
            16.
        } else {
            8.
        };
        // 标题带负下边距，和下块的顶部间距折叠后剩 6px。
        let bottom = match prev {
            BlockKind::Heading(_) if matches!(next, BlockKind::Heading(_)) => -10.,
            BlockKind::Heading(_) => -2.,
            _ => 0.,
        };
        return top + bottom;
    }
    let bottom = answer_bottom(prev);
    let mut top = answer_top(next);
    // 标题自己的下边距决定与下一节的间距（markdown.css 的相邻标题覆盖规则）。
    if matches!(prev, BlockKind::Heading(_))
        && !matches!(next, BlockKind::Heading(_) | BlockKind::Rule)
    {
        top = 0.;
    }
    bottom.max(top)
}

fn answer_top(block: BlockKind) -> f32 {
    match block {
        BlockKind::Paragraph => 0.,
        BlockKind::Heading(level) => match level {
            1 | 2 => 24.,
            _ => 20.,
        },
        BlockKind::List => 16.,
        BlockKind::CodeBlock => 12.,
        BlockKind::Quote => 16.,
        BlockKind::Rule => 12.,
        BlockKind::Table => 16.,
    }
}

fn answer_bottom(block: BlockKind) -> f32 {
    match block {
        BlockKind::Paragraph => 12.,
        BlockKind::Heading(level) => match level {
            1 => 12.,
            2 => 10.,
            _ => 8.,
        },
        BlockKind::List | BlockKind::CodeBlock | BlockKind::Quote | BlockKind::Table => 16.,
        BlockKind::Rule => 12.,
    }
}

fn item_block_gap(prev: &Block<'_>, next: &Block<'_>, kind: MarkdownKind) -> f32 {
    if matches!(next, Block::List { .. }) {
        return 4.;
    }
    if matches!(prev, Block::List { .. }) {
        return if kind == MarkdownKind::Input { 4. } else { 0. };
    }
    if matches!(prev, Block::Paragraph(_)) && matches!(next, Block::Paragraph(_)) {
        return 8.;
    }
    block_gap_kind(prev.kind(), next.kind(), kind)
}
