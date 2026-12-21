// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! Markdown 语法树：块级节点与行内节点。

use std::borrow::Cow;

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Block<'a> {
    Paragraph(Vec<Inline<'a>>),
    Heading {
        level: u8,
        inlines: Vec<Inline<'a>>,
    },
    CodeBlock {
        language: Option<&'a str>,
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
    Link { text: Vec<Inline<'a>>, url: &'a str },
}
