// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! Markdown 语法树：块级节点与行内节点。

use std::borrow::Cow;

/// 顶层块的类别；块间距只依赖类别，不需要为此解析相邻块的正文。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum BlockKind {
    Paragraph,
    Heading(u8),
    CodeBlock,
    List,
    Quote,
    Rule,
    Table,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Block<'a> {
    Paragraph(Vec<Inline<'a>>),
    Heading {
        level: u8,
        inlines: Vec<Inline<'a>>,
    },
    CodeBlock {
        language: Option<String>,
        code: Cow<'a, str>,
    },
    List {
        ordered: bool,
        start: u64,
        items: Vec<Vec<Block<'a>>>,
    },
    Quote(Vec<Block<'a>>),
    Rule,
    Table {
        alignments: Vec<Alignment>,
        headers: Vec<Vec<Inline<'a>>>,
        rows: Vec<Vec<Vec<Inline<'a>>>>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Alignment {
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Inline<'a> {
    Text(Cow<'a, str>),
    SoftBreak,
    HardBreak,
    Code(Cow<'a, str>),
    Strong(Vec<Inline<'a>>),
    Emphasis(Vec<Inline<'a>>),
    Strike(Vec<Inline<'a>>),
    Link { text: Vec<Inline<'a>>, url: String },
}

impl<'a> Block<'a> {
    pub(super) fn kind(&self) -> BlockKind {
        match self {
            Block::Paragraph(_) => BlockKind::Paragraph,
            Block::Heading { level, .. } => BlockKind::Heading(*level),
            Block::CodeBlock { .. } => BlockKind::CodeBlock,
            Block::List { .. } => BlockKind::List,
            Block::Quote(_) => BlockKind::Quote,
            Block::Rule => BlockKind::Rule,
            Block::Table { .. } => BlockKind::Table,
        }
    }

    /// 把借用自源文本的语法树整体转成拥有所有权的版本，便于跨帧缓存。
    pub(super) fn into_owned(self) -> Block<'static> {
        match self {
            Block::Paragraph(inlines) => {
                Block::Paragraph(inlines.into_iter().map(Inline::into_owned).collect())
            }
            Block::Heading { level, inlines } => Block::Heading {
                level,
                inlines: inlines.into_iter().map(Inline::into_owned).collect(),
            },
            Block::CodeBlock { language, code } => Block::CodeBlock {
                language,
                code: Cow::Owned(code.into_owned()),
            },
            Block::List {
                ordered,
                start,
                items,
            } => Block::List {
                ordered,
                start,
                items: items
                    .into_iter()
                    .map(|item| item.into_iter().map(Block::into_owned).collect())
                    .collect(),
            },
            Block::Quote(blocks) => {
                Block::Quote(blocks.into_iter().map(Block::into_owned).collect())
            }
            Block::Rule => Block::Rule,
            Block::Table {
                alignments,
                headers,
                rows,
            } => Block::Table {
                alignments,
                headers: headers
                    .into_iter()
                    .map(|cell| cell.into_iter().map(Inline::into_owned).collect())
                    .collect(),
                rows: rows
                    .into_iter()
                    .map(|row| {
                        row.into_iter()
                            .map(|cell| cell.into_iter().map(Inline::into_owned).collect())
                            .collect()
                    })
                    .collect(),
            },
        }
    }
}

impl<'a> Inline<'a> {
    fn into_owned(self) -> Inline<'static> {
        match self {
            Inline::Text(text) => Inline::Text(Cow::Owned(text.into_owned())),
            Inline::SoftBreak => Inline::SoftBreak,
            Inline::HardBreak => Inline::HardBreak,
            Inline::Code(code) => Inline::Code(Cow::Owned(code.into_owned())),
            Inline::Strong(children) => {
                Inline::Strong(children.into_iter().map(Inline::into_owned).collect())
            }
            Inline::Emphasis(children) => {
                Inline::Emphasis(children.into_iter().map(Inline::into_owned).collect())
            }
            Inline::Strike(children) => {
                Inline::Strike(children.into_iter().map(Inline::into_owned).collect())
            }
            Inline::Link { text, url } => Inline::Link {
                text: text.into_iter().map(Inline::into_owned).collect(),
                url,
            },
        }
    }
}
