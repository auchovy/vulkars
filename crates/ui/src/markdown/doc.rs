// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 窗口化 Markdown 文档：仅维护块边界，按增量扫描冻结已完成的前缀。
//!
//! 文档不持有源文本，也不保存整段 AST；渲染时由调用方按块范围提供源切片。
//! 流式追加只扫描尾部未冻结区域，历史块的范围与顺序保持不变。

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::ops::Range;
use std::rc::Rc;

use super::ast::BlockKind;
use super::block::{
    delimiter_alignments, fence_open, heading, is_fence_close, is_quote, is_rule, list_marker,
    split_table_row, starts_block, strip_quote,
};
use super::cache::{BlockKey, block_key};
use super::text::leading_spaces;

/// 文档状态注册表的软上限，超出时按创建顺序淘汰最老条目。
const MAX_DOCS: usize = 16384;

#[derive(Clone, Debug)]
pub(super) struct BlockSpan {
    pub(super) range: Range<usize>,
    pub(super) kind: BlockKind,
    /// 冻结块的源内容指纹；未冻结的尾部块为 `None`。
    pub(super) key: Option<BlockKey>,
}

#[derive(Clone)]
enum OpenState {
    Paragraph {
        lines: usize,
        last_line_start: usize,
        last_has_pipe: bool,
    },
    Fence {
        ch: char,
        len: usize,
    },
    Quote {
        last_nonblank: bool,
    },
    List {
        base_indent: usize,
        ordered: bool,
        content_indent: usize,
        last_nonblank: bool,
        after_blank: bool,
        /// 列表块只含首行且首行含管道符时记录其起点，供下一行升级为表格。
        table_header: Option<usize>,
    },
    Table,
}

#[derive(Clone)]
struct OpenBlock {
    start: usize,
    state: OpenState,
}

#[derive(Clone)]
struct Checkpoint {
    processed: usize,
    blocks_len: usize,
    tail: Option<BlockSpan>,
    open: Option<OpenBlock>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PrefixKind {
    /// 行首目前只有不超过 3 个空格，还不能判定。
    Pending,
    /// 行首已确定不可能成为块起始或表格分隔行。
    Plain,
    /// 行首是块起始候选字符，需要完整检查。
    Special,
}

/// 行首分类：普通字符开头的行永远不会变成块起始或表格分隔行。
fn probe_prefix(line: &str) -> PrefixKind {
    let mut spaces = 0;
    for ch in line.chars() {
        if ch == ' ' && spaces < 4 {
            spaces += 1;
            continue;
        }
        if spaces >= 4 {
            return PrefixKind::Plain;
        }
        return if is_special_start(ch) {
            PrefixKind::Special
        } else {
            PrefixKind::Plain
        };
    }
    if spaces >= 4 {
        PrefixKind::Plain
    } else {
        PrefixKind::Pending
    }
}

fn is_special_start(ch: char) -> bool {
    matches!(
        ch,
        '#' | '>' | '-' | '+' | '*' | '_' | '~' | '`' | '|' | ':'
    ) || ch.is_ascii_digit()
        || ch.is_whitespace()
}

#[derive(Clone, Copy)]
struct LineFacts {
    blank: bool,
    has_pipe: bool,
    plain: bool,
}

impl LineFacts {
    fn full(line: &str) -> Self {
        Self {
            blank: line.trim().is_empty(),
            has_pipe: line.contains('|'),
            plain: probe_prefix(line) == PrefixKind::Plain,
        }
    }
}

/// 末尾未完成行的增量特征，追加时只观察新增字节而不是重扫整行。
struct PendingLine {
    start: usize,
    seen: usize,
    nonblank: bool,
    has_pipe: bool,
    prefix: PrefixKind,
}

impl PendingLine {
    fn new(start: usize) -> Self {
        Self {
            start,
            seen: start,
            nonblank: false,
            has_pipe: false,
            prefix: PrefixKind::Pending,
        }
    }

    fn observe(&mut self, text: &str) {
        if self.seen < text.len() {
            let delta = &text[self.seen..];
            if !self.nonblank {
                self.nonblank = delta.chars().any(|ch| !ch.is_whitespace());
            }
            if !self.has_pipe {
                self.has_pipe = delta.contains('|');
            }
            self.seen = text.len();
        }
        if self.prefix == PrefixKind::Pending {
            self.prefix = probe_prefix(&text[self.start..]);
        }
    }

    fn facts(&self) -> LineFacts {
        LineFacts {
            blank: !self.nonblank,
            has_pipe: self.has_pipe,
            plain: self.prefix == PrefixKind::Plain,
        }
    }
}

#[derive(Default)]
struct BlockScanner {
    processed: usize,
    source_len: usize,
    /// 上次同步文本的来源标识；相同来源只可能追加，改写会换新来源。
    revision: Option<u64>,
    finalized: bool,
    blocks: Vec<BlockSpan>,
    /// 第一个可能缺少指纹的块下标；其前的块指纹都已算好。
    keys_from: usize,
    open: Option<OpenBlock>,
    checkpoint: Option<Checkpoint>,
    pending: Option<PendingLine>,
}

impl BlockScanner {
    fn sync(&mut self, text: &str, revision: Option<u64>, streaming: bool) {
        let len = text.len();
        if revision.is_some() && self.revision == revision && len == self.source_len {
            // 同一份来源且长度未变：文本未变，只更新冻结标记并补冻结尾部块指纹。
            self.finalized = !streaming;
            self.finalize_keys(text);
            return;
        }
        let append = revision.is_some()
            && self.revision == revision
            && len >= self.source_len;
        if append {
            if let Some(checkpoint) = self.checkpoint.take() {
                self.restore(checkpoint);
            }
            if self.open.is_some() {
                self.invalidate_last();
            }
        } else {
            self.reset();
        }
        self.scan(text);
        self.finalized = !streaming;
        self.revision = revision;
        self.source_len = len;
        self.finalize_keys(text);
    }

    /// 给已冻结的块补算内容指纹；只处理从 `keys_from` 起尚未计算的尾部。
    fn finalize_keys(&mut self, text: &str) {
        let frozen_end = if self.finalized || self.open.is_none() {
            self.blocks.len()
        } else {
            self.blocks.len().saturating_sub(1)
        };
        let from = self.keys_from.min(frozen_end);
        for block in &mut self.blocks[from..frozen_end] {
            if block.key.is_none()
                && let Some(slice) = text.get(block.range.clone())
            {
                block.key = Some(block_key(slice));
            }
        }
        self.keys_from = frozen_end;
    }

    /// 标记最后一块需要重算指纹。
    fn invalidate_last(&mut self) {
        if let Some(last) = self.blocks.last_mut() {
            last.key = None;
            self.keys_from = self.keys_from.min(self.blocks.len() - 1);
        }
    }

    fn reset(&mut self) {
        self.processed = 0;
        self.blocks.clear();
        self.keys_from = 0;
        self.open = None;
        self.checkpoint = None;
        self.pending = None;
    }

    fn restore(&mut self, checkpoint: Checkpoint) {
        self.processed = checkpoint.processed;
        self.blocks.truncate(checkpoint.blocks_len);
        if let Some(tail) = checkpoint.tail
            && checkpoint.blocks_len > 0
        {
            self.blocks[checkpoint.blocks_len - 1] = tail;
        }
        self.keys_from = self.keys_from.min(self.blocks.len());
        if self.blocks.last().is_some_and(|block| block.key.is_none()) {
            self.keys_from = self.keys_from.min(self.blocks.len() - 1);
        }
        self.open = checkpoint.open;
    }

    fn scan(&mut self, text: &str) {
        let bytes = text.as_bytes();
        loop {
            if self.processed >= text.len() {
                self.checkpoint = None;
                break;
            }
            let start = self.processed;
            if let Some(relative) = bytes[start..].iter().position(|&byte| byte == b'\n') {
                let next = start + relative + 1;
                let line = trim_cr(&text[start..next - 1]);
                self.checkpoint = None;
                self.pending = None;
                let facts = LineFacts::full(line);
                self.process_line(text, line, start, next, facts);
                self.processed = next;
            } else {
                let line = trim_cr(&text[start..]);
                self.checkpoint = Some(Checkpoint {
                    processed: start,
                    blocks_len: self.blocks.len(),
                    tail: self.blocks.last().cloned(),
                    open: self.open.clone(),
                });
                let mut pending = match self.pending.take() {
                    Some(pending) if pending.start == start => pending,
                    _ => PendingLine::new(start),
                };
                pending.observe(text);
                let facts = pending.facts();
                self.pending = Some(pending);
                self.process_line(text, line, start, text.len(), facts);
                break;
            }
        }
        if self.open.is_some()
            && let Some(last) = self.blocks.last_mut()
        {
            last.range.end = text.len();
        }
    }

    fn process_line(&mut self, text: &str, line: &str, start: usize, end: usize, facts: LineFacts) {
        // 当前行可能先关闭前一个块，再作为新块重新处理一次。
        loop {
            let blank = facts.blank;
            let Some(open) = self.open.take() else {
                if blank {
                    return;
                }
                if facts.plain {
                    self.start_paragraph(start, end, facts.has_pipe);
                    return;
                }
                self.start_block(line, start, end, facts.has_pipe);
                return;
            };
            let open_start = open.start;
            match open.state {
                OpenState::Fence { ch, len } => {
                    self.extend_last(end);
                    if facts.plain || !is_fence_close(line, ch, len) {
                        self.open = Some(open);
                    }
                    return;
                }
                OpenState::Paragraph {
                    lines,
                    last_line_start,
                    last_has_pipe,
                } => {
                    if blank {
                        self.close_last(start);
                        return;
                    }
                    if last_has_pipe
                        && !facts.plain
                        && starts_table(text, last_line_start, line)
                    {
                        if lines == 1 {
                            self.set_last_kind(BlockKind::Table);
                            self.extend_last(end);
                        } else {
                            self.close_last(last_line_start);
                            self.push_block(BlockSpan {
                                range: last_line_start..end,
                                kind: BlockKind::Table,
                                key: None,
                            });
                        }
                        self.open = Some(OpenBlock {
                            start: last_line_start,
                            state: OpenState::Table,
                        });
                        return;
                    }
                    if !facts.plain && starts_block(line) {
                        self.close_last(start);
                        continue;
                    }
                    self.extend_last(end);
                    self.open = Some(OpenBlock {
                        start: open_start,
                        state: OpenState::Paragraph {
                            lines: lines + 1,
                            last_line_start: start,
                            last_has_pipe: facts.has_pipe,
                        },
                    });
                    return;
                }
                OpenState::Table => {
                    if blank || !facts.has_pipe || leading_spaces(line) > 3 {
                        self.close_last(start);
                        continue;
                    }
                    self.extend_last(end);
                    self.open = Some(open);
                    return;
                }
                OpenState::Quote { last_nonblank } => {
                    if blank {
                        self.close_last(start);
                        return;
                    }
                    if !facts.plain
                        && let Some(stripped) = strip_quote(line)
                    {
                        self.extend_last(end);
                        self.open = Some(OpenBlock {
                            start: open_start,
                            state: OpenState::Quote {
                                last_nonblank: !stripped.trim().is_empty(),
                            },
                        });
                        return;
                    }
                    if last_nonblank && (facts.plain || !starts_block(line)) {
                        self.extend_last(end);
                        self.open = Some(open);
                        return;
                    }
                    self.close_last(start);
                    continue;
                }
                OpenState::List {
                    base_indent,
                    ordered,
                    content_indent,
                    last_nonblank,
                    after_blank,
                    table_header,
                } => {
                    if let Some(header_start) = table_header
                        && !facts.plain
                        && starts_table(text, header_start, line)
                    {
                        self.set_last_kind(BlockKind::Table);
                        self.extend_last(end);
                        self.open = Some(OpenBlock {
                            start: header_start,
                            state: OpenState::Table,
                        });
                        return;
                    }
                    if blank {
                        self.extend_last(end);
                        self.open = Some(OpenBlock {
                            start: open_start,
                            state: OpenState::List {
                                base_indent,
                                ordered,
                                content_indent,
                                last_nonblank,
                                after_blank: true,
                                table_header: None,
                            },
                        });
                        return;
                    }
                    if !facts.plain
                        && let Some(marker) = list_marker(line)
                    {
                        if marker.indent == base_indent {
                            if marker.ordered == ordered {
                                let tail = &line[marker.content_start.min(line.len())..];
                                self.extend_last(end);
                                self.open = Some(OpenBlock {
                                    start: open_start,
                                    state: OpenState::List {
                                        base_indent,
                                        ordered,
                                        content_indent: marker.content_indent,
                                        last_nonblank: !tail.trim().is_empty(),
                                        after_blank: false,
                                        table_header: None,
                                    },
                                });
                                return;
                            }
                            self.close_last(start);
                            continue;
                        }
                    }
                    let indent = leading_spaces(line);
                    if indent >= content_indent
                        || (!after_blank
                            && !facts.plain
                            && indent >= base_indent + 2
                            && list_marker(line).is_some())
                        || (!after_blank
                            && last_nonblank
                            && (facts.plain || !starts_block(line)))
                    {
                        self.extend_last(end);
                        self.open = Some(OpenBlock {
                            start: open_start,
                            state: OpenState::List {
                                base_indent,
                                ordered,
                                content_indent,
                                last_nonblank: true,
                                after_blank: false,
                                table_header: None,
                            },
                        });
                        return;
                    }
                    self.close_last(start);
                }
            }
        }
    }

    fn start_block(&mut self, line: &str, start: usize, end: usize, has_pipe: bool) {
        if let Some(open) = fence_open(line) {
            self.push_block(BlockSpan {
                range: start..end,
                kind: BlockKind::CodeBlock,
                key: None,
            });
            self.open = Some(OpenBlock {
                start,
                state: OpenState::Fence {
                    ch: open.ch,
                    len: open.len,
                },
            });
            return;
        }
        if let Some((level, _)) = heading(line) {
            self.push_block(BlockSpan {
                range: start..end,
                kind: BlockKind::Heading(level),
                key: None,
            });
            self.open = None;
            return;
        }
        if is_rule(line) {
            self.push_block(BlockSpan {
                range: start..end,
                kind: BlockKind::Rule,
                key: None,
            });
            self.open = None;
            return;
        }
        if is_quote(line) {
            let last_nonblank = strip_quote(line).is_some_and(|content| !content.trim().is_empty());
            self.push_block(BlockSpan {
                range: start..end,
                kind: BlockKind::Quote,
                key: None,
            });
            self.open = Some(OpenBlock {
                start,
                state: OpenState::Quote { last_nonblank },
            });
            return;
        }
        if let Some(marker) = list_marker(line) {
            let tail = &line[marker.content_start.min(line.len())..];
            self.push_block(BlockSpan {
                range: start..end,
                kind: BlockKind::List,
                key: None,
            });
            self.open = Some(OpenBlock {
                start,
                state: OpenState::List {
                    base_indent: marker.indent,
                    ordered: marker.ordered,
                    content_indent: marker.content_indent,
                    last_nonblank: !tail.trim().is_empty(),
                    after_blank: false,
                    table_header: has_pipe.then_some(start),
                },
            });
            return;
        }
        self.start_paragraph(start, end, has_pipe);
    }

    fn start_paragraph(&mut self, start: usize, end: usize, has_pipe: bool) {
        self.push_block(BlockSpan {
            range: start..end,
            kind: BlockKind::Paragraph,
            key: None,
        });
        self.open = Some(OpenBlock {
            start,
            state: OpenState::Paragraph {
                lines: 1,
                last_line_start: start,
                last_has_pipe: has_pipe,
            },
        });
    }

    fn push_block(&mut self, span: BlockSpan) {
        self.blocks.push(span);
        self.keys_from = self.keys_from.min(self.blocks.len() - 1);
    }

    fn extend_last(&mut self, end: usize) {
        if let Some(last) = self.blocks.last_mut() {
            last.range.end = end;
        }
        self.invalidate_last();
    }

    fn close_last(&mut self, end: usize) {
        if let Some(last) = self.blocks.last_mut()
            && end >= last.range.start
        {
            last.range.end = end;
        }
        self.invalidate_last();
    }

    fn set_last_kind(&mut self, kind: BlockKind) {
        if let Some(last) = self.blocks.last_mut() {
            last.kind = kind;
        }
        self.invalidate_last();
    }
}

/// 上一行可作表头且当前行是列数匹配的分隔行时判定为表格起始。
fn starts_table(text: &str, header_start: usize, line: &str) -> bool {
    let header = line_at(text, header_start);
    if leading_spaces(header) > 3 || !header.contains('|') {
        return false;
    }
    let Some(alignments) = delimiter_alignments(line) else {
        return false;
    };
    let columns = split_table_row(header).len();
    columns > 0 && columns == alignments.len()
}

fn line_at(text: &str, start: usize) -> &str {
    let rest = &text[start..];
    let end = rest.find('\n').unwrap_or(rest.len());
    trim_cr(&rest[..end])
}

fn trim_cr(line: &str) -> &str {
    line.strip_suffix('\r').unwrap_or(line)
}

/// 窗口化 Markdown 文档：跨帧持有块边界与增量扫描状态。
pub struct MarkdownDoc {
    scanner: RefCell<BlockScanner>,
}

impl Default for MarkdownDoc {
    fn default() -> Self {
        Self::new()
    }
}

impl MarkdownDoc {
    pub fn new() -> Self {
        Self {
            scanner: RefCell::new(BlockScanner::default()),
        }
    }

    /// 同步源文本；`revision` 是文本来源标识，同一来源增长时才做增量扫描。
    pub fn sync(&self, text: &str, revision: Option<u64>, streaming: bool) {
        self.scanner.borrow_mut().sync(text, revision, streaming);
    }

    pub fn block_count(&self) -> usize {
        self.scanner.borrow().blocks.len()
    }

    pub(super) fn block(&self, index: usize) -> Option<BlockSpan> {
        self.scanner.borrow().blocks.get(index).cloned()
    }

    pub(super) fn block_kind(&self, index: usize) -> Option<BlockKind> {
        self.scanner
            .borrow()
            .blocks
            .get(index)
            .map(|span| span.kind)
    }
}

/// 按稳定文档键共享受状态；回答页与各类过程文本共用同一套增量扫描器。
#[derive(Clone, Default)]
pub struct MarkdownDocs {
    inner: Rc<RefCell<DocsState>>,
}

#[derive(Default)]
struct DocsState {
    docs: HashMap<String, Rc<MarkdownDoc>>,
    order: VecDeque<String>,
}

impl MarkdownDocs {
    pub fn new() -> Self {
        Self::default()
    }

    /// 取或创建文档并同步文本；返回的句柄可在渲染期间独立持有。
    pub fn doc(
        &self,
        key: &str,
        text: &str,
        revision: Option<u64>,
        streaming: bool,
    ) -> Rc<MarkdownDoc> {
        let existing = self.inner.borrow().docs.get(key).cloned();
        let doc = match existing {
            Some(doc) => doc,
            None => {
                let doc = Rc::new(MarkdownDoc::new());
                let mut state = self.inner.borrow_mut();
                if state.docs.len() >= MAX_DOCS
                    && let Some(oldest) = state.order.pop_front()
                {
                    state.docs.remove(&oldest);
                }
                state.order.push_back(key.to_owned());
                state.docs.insert(key.to_owned(), doc.clone());
                doc
            }
        };
        doc.sync(text, revision, streaming);
        doc
    }

    /// 已同步文档的只读查询；渲染列表项时直接复用，不重复扫描。
    pub fn get(&self, key: &str) -> Option<Rc<MarkdownDoc>> {
        self.inner.borrow().docs.get(key).cloned()
    }

    pub fn clear(&self) {
        let mut state = self.inner.borrow_mut();
        state.docs.clear();
        state.order.clear();
    }
}
