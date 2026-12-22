// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 块级语法解析：标题、围栏代码块、引用、列表、表格与段落。

use std::borrow::Cow;

use super::MAX_BLOCK_DEPTH;
use super::ast::{Alignment, Block, Inline};
use super::inline::parse_inline;
use super::text::{leading_spaces, split_hard_break, strip_indent, strip_leading_spaces};

pub(super) fn parse_blocks<'a>(text: &'a str) -> Vec<Block<'a>> {
    let lines: Vec<&'a str> = text.lines().collect();
    parse_lines(&lines, 0)
}

fn parse_lines<'a>(lines: &[&'a str], depth: usize) -> Vec<Block<'a>> {
    if depth >= MAX_BLOCK_DEPTH {
        let mut inlines = Vec::new();
        for (index, line) in lines.iter().enumerate() {
            if index > 0 {
                inlines.push(Inline::SoftBreak);
            }
            inlines.extend(parse_inline(strip_leading_spaces(line)));
        }
        return vec![Block::Paragraph(inlines)];
    }
    let mut blocks = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        if line.trim().is_empty() {
            i += 1;
            continue;
        }
        if let Some(open) = fence_open(line) {
            let (code, next) = collect_fence(lines, i, &open);
            blocks.push(Block::CodeBlock {
                language: open.language.map(str::to_owned),
                code,
            });
            i = next;
            continue;
        }
        if let Some((level, content)) = heading(line) {
            blocks.push(Block::Heading {
                level,
                inlines: parse_inline(content),
            });
            i += 1;
            continue;
        }
        if is_rule(line) {
            blocks.push(Block::Rule);
            i += 1;
            continue;
        }
        if is_quote(line) {
            let (quote_lines, next) = collect_quote(lines, i);
            blocks.push(Block::Quote(parse_lines(&quote_lines, depth + 1)));
            i = next;
            continue;
        }
        if let Some((table, next)) = parse_table(lines, i) {
            blocks.push(table);
            i = next;
            continue;
        }
        if let Some(marker) = list_marker(line) {
            let (list, next) = parse_list(lines, i, &marker, depth);
            blocks.push(list);
            i = next;
            continue;
        }
        let (paragraph, next) = parse_paragraph(lines, i);
        blocks.push(paragraph);
        i = next;
    }
    blocks
}

pub(super) struct FenceOpen<'a> {
    pub(super) ch: char,
    pub(super) len: usize,
    pub(super) indent: usize,
    pub(super) language: Option<&'a str>,
}

pub(super) fn fence_open<'a>(line: &'a str) -> Option<FenceOpen<'a>> {
    let indent = leading_spaces(line);
    if indent > 3 {
        return None;
    }
    let rest = &line[indent..];
    let ch = rest.chars().next()?;
    if ch != '`' && ch != '~' {
        return None;
    }
    let len = rest.chars().take_while(|&c| c == ch).count();
    if len < 3 {
        return None;
    }
    let info = &rest[len..];
    // CommonMark：反引号围栏的信息串不能再包含反引号。
    if ch == '`' && info.contains('`') {
        return None;
    }
    let language = info.split_whitespace().next();
    Some(FenceOpen {
        ch,
        len,
        indent,
        language,
    })
}

fn collect_fence<'a>(lines: &[&'a str], start: usize, open: &FenceOpen) -> (Cow<'a, str>, usize) {
    let mut code_lines = Vec::new();
    let mut i = start + 1;
    while i < lines.len() {
        if is_fence_close(lines[i], open.ch, open.len) {
            i += 1;
            break;
        }
        code_lines.push(strip_indent(lines[i], open.indent));
        i += 1;
    }
    let code = match code_lines.len() {
        0 => Cow::Borrowed(""),
        1 => Cow::Borrowed(code_lines[0]),
        _ => Cow::Owned(code_lines.join("\n")),
    };
    (code, i)
}

pub(super) fn is_fence_close(line: &str, ch: char, len: usize) -> bool {
    let indent = leading_spaces(line);
    if indent > 3 {
        return false;
    }
    let rest = &line[indent..];
    let count = rest.chars().take_while(|&c| c == ch).count();
    count >= len && rest[count..].trim().is_empty()
}

pub(super) fn heading<'a>(line: &'a str) -> Option<(u8, &'a str)> {
    let indent = leading_spaces(line);
    if indent > 3 {
        return None;
    }
    let rest = &line[indent..];
    let level = rest.chars().take_while(|&c| c == '#').count();
    if !(1..=6).contains(&level) {
        return None;
    }
    let after = &rest[level..];
    if !after.is_empty() && !after.starts_with(' ') && !after.starts_with('\t') {
        return None;
    }
    let content = after.trim();
    let without_hashes = content.trim_end_matches('#');
    let content = if without_hashes.is_empty() {
        ""
    } else if without_hashes.ends_with(' ') || without_hashes.ends_with('\t') {
        without_hashes.trim_end()
    } else {
        content
    };
    Some((level as u8, content))
}

pub(super) fn is_rule(line: &str) -> bool {
    if leading_spaces(line) > 3 {
        return false;
    }
    let mut marker = None;
    let mut count = 0;
    for ch in line.trim().chars() {
        if ch == ' ' || ch == '\t' {
            continue;
        }
        if !matches!(ch, '-' | '*' | '_') {
            return false;
        }
        if marker.is_some_and(|m| m != ch) {
            return false;
        }
        marker = Some(ch);
        count += 1;
    }
    marker.is_some() && count >= 3
}

pub(super) fn is_quote(line: &str) -> bool {
    let indent = leading_spaces(line);
    indent <= 3 && line[indent..].starts_with('>')
}

pub(super) fn strip_quote<'a>(line: &'a str) -> Option<&'a str> {
    let indent = leading_spaces(line);
    if indent > 3 {
        return None;
    }
    let rest = line[indent..].strip_prefix('>')?;
    Some(rest.strip_prefix(' ').unwrap_or(rest))
}

fn collect_quote<'a>(lines: &[&'a str], start: usize) -> (Vec<&'a str>, usize) {
    let mut out = Vec::new();
    let mut i = start;
    while i < lines.len() {
        if let Some(stripped) = strip_quote(lines[i]) {
            out.push(stripped);
            i += 1;
            continue;
        }
        let line = lines[i];
        let lazy = !line.trim().is_empty()
            && out.last().is_some_and(|line| !line.trim().is_empty())
            && !starts_block(line);
        if !lazy {
            break;
        }
        out.push(line.trim_start());
        i += 1;
    }
    (out, i)
}

pub(super) fn starts_block(line: &str) -> bool {
    fence_open(line).is_some()
        || heading(line).is_some()
        || is_rule(line)
        || is_quote(line)
        || list_marker(line).is_some()
}

#[derive(Clone, Copy)]
pub(super) struct ListMarker {
    pub(super) indent: usize,
    pub(super) ordered: bool,
    pub(super) number: u64,
    pub(super) content_start: usize,
    pub(super) content_indent: usize,
}

pub(super) fn list_marker(line: &str) -> Option<ListMarker> {
    let indent = leading_spaces(line);
    if indent > 3 {
        return None;
    }
    let rest = &line[indent..];
    let bytes = rest.as_bytes();
    let (ordered, number, marker_len) = if bytes
        .first()
        .is_some_and(|b| matches!(b, b'-' | b'+' | b'*'))
    {
        (false, 0, 1)
    } else {
        let digits = rest.chars().take_while(|c| c.is_ascii_digit()).count();
        if digits == 0 || digits > 9 {
            return None;
        }
        let delim = *rest.as_bytes().get(digits)?;
        if delim != b'.' && delim != b')' {
            return None;
        }
        let number: u64 = rest[..digits].parse().ok()?;
        (true, number, digits + 1)
    };
    let after = &rest[marker_len..];
    if !after.is_empty() && !after.starts_with(' ') && !after.starts_with('\t') {
        return None;
    }
    let spaces = after.chars().take_while(|&c| c == ' ' || c == '\t').count();
    let skip = if after.is_empty() {
        0
    } else if spaces <= 4 {
        spaces
    } else {
        1
    };
    let content_start = indent + marker_len + skip;
    let content_indent = indent + marker_len + if after.is_empty() { 1 } else { skip };
    Some(ListMarker {
        indent,
        ordered,
        number,
        content_start,
        content_indent,
    })
}

fn parse_list<'a>(
    lines: &[&'a str],
    start: usize,
    first: &ListMarker,
    depth: usize,
) -> (Block<'a>, usize) {
    let base_indent = first.indent;
    let ordered = first.ordered;
    let mut start_number = 0;
    let mut items = Vec::new();
    let mut i = start;
    while i < lines.len() {
        let Some(marker) = list_marker(lines[i]) else {
            break;
        };
        if marker.indent != base_indent || marker.ordered != ordered {
            break;
        }
        if items.is_empty() && ordered {
            start_number = marker.number;
        }
        let (item_lines, next) = collect_list_item(lines, i, &marker, base_indent);
        items.push(parse_lines(&item_lines, depth + 1));
        i = next;
        if i >= lines.len() {
            break;
        }
        match list_marker(lines[i]) {
            Some(next) if next.indent == base_indent && next.ordered == ordered => {}
            _ => break,
        }
    }
    (
        Block::List {
            ordered,
            start: start_number,
            items,
        },
        i,
    )
}

fn collect_list_item<'a>(
    lines: &[&'a str],
    mut i: usize,
    marker: &ListMarker,
    base_indent: usize,
) -> (Vec<&'a str>, usize) {
    let line = lines[i];
    let start = marker.content_start.min(line.len());
    let mut item_lines = vec![&line[start..]];
    i += 1;
    while i < lines.len() {
        let line = lines[i];
        if line.trim().is_empty() {
            let mut k = i;
            while k < lines.len() && lines[k].trim().is_empty() {
                k += 1;
            }
            if k >= lines.len() {
                i = k;
                break;
            }
            if let Some(next) = list_marker(lines[k]) {
                if next.indent == base_indent {
                    i = k;
                    break;
                }
            }
            if leading_spaces(lines[k]) >= marker.content_indent {
                item_lines.push("");
                i = k;
                continue;
            }
            i = k;
            break;
        }
        let indent = leading_spaces(line);
        if let Some(next) = list_marker(line) {
            if next.indent == base_indent {
                break;
            }
        }
        if indent >= marker.content_indent {
            item_lines.push(strip_indent(line, marker.content_indent));
            i += 1;
            continue;
        }
        if indent >= base_indent + 2 && list_marker(line).is_some() {
            item_lines.push(strip_indent(line, indent));
            i += 1;
            continue;
        }
        let last_nonblank = item_lines.last().is_some_and(|l| !l.trim().is_empty());
        if last_nonblank && !starts_block(line) {
            let strip = if indent <= base_indent { 0 } else { indent };
            item_lines.push(strip_indent(line, strip));
            i += 1;
            continue;
        }
        break;
    }
    (item_lines, i)
}

fn parse_paragraph<'a>(lines: &[&'a str], start: usize) -> (Block<'a>, usize) {
    let mut inlines = Vec::new();
    let mut pending_break = None;
    let mut i = start;
    while i < lines.len() {
        let line = lines[i];
        if line.trim().is_empty() {
            break;
        }
        if i > start && starts_block(line) {
            break;
        }
        if i > start && table_start(lines, i) {
            break;
        }
        let (text, hard) = split_hard_break(strip_leading_spaces(line));
        if let Some(break_kind) = pending_break.take() {
            inlines.push(break_kind);
        }
        inlines.extend(parse_inline(text));
        pending_break = Some(if hard {
            Inline::HardBreak
        } else {
            Inline::SoftBreak
        });
        i += 1;
    }
    (Block::Paragraph(inlines), i)
}

fn table_start(lines: &[&str], index: usize) -> bool {
    if index + 1 >= lines.len() {
        return false;
    }
    let header = lines[index];
    if leading_spaces(header) > 3 || !header.contains('|') {
        return false;
    }
    let Some(alignments) = delimiter_alignments(lines[index + 1]) else {
        return false;
    };
    let columns = split_table_row(header).len();
    columns > 0 && columns == alignments.len()
}

pub(super) fn parse_table<'a>(lines: &[&'a str], start: usize) -> Option<(Block<'a>, usize)> {
    if !table_start(lines, start) {
        return None;
    }
    let alignments = delimiter_alignments(lines[start + 1])?;
    let headers: Vec<Vec<Inline>> = split_table_row(lines[start])
        .into_iter()
        .map(parse_inline)
        .collect();
    let columns = headers.len();
    let mut rows = Vec::new();
    let mut i = start + 2;
    while i < lines.len() {
        let line = lines[i];
        if line.trim().is_empty() || !line.contains('|') || leading_spaces(line) > 3 {
            break;
        }
        let mut cells: Vec<Vec<Inline>> = split_table_row(line)
            .into_iter()
            .map(parse_inline)
            .collect();
        cells.truncate(columns);
        while cells.len() < columns {
            cells.push(Vec::new());
        }
        rows.push(cells);
        i += 1;
    }
    Some((
        Block::Table {
            alignments,
            headers,
            rows,
        },
        i,
    ))
}

pub(super) fn delimiter_alignments(line: &str) -> Option<Vec<Alignment>> {
    if leading_spaces(line) > 3 {
        return None;
    }
    let trimmed = line.trim();
    if !trimmed.contains('-') {
        return None;
    }
    let inner = trimmed.strip_prefix('|').unwrap_or(trimmed);
    let inner = inner.strip_suffix('|').unwrap_or(inner);
    let mut alignments = Vec::new();
    for cell in inner.split('|') {
        let cell = cell.trim();
        if cell.is_empty() {
            return None;
        }
        let left = cell.starts_with(':');
        let right = cell.ends_with(':');
        let begin = usize::from(left);
        let end = cell.len().saturating_sub(usize::from(right));
        if begin >= end {
            return None;
        }
        if !cell[begin..end].chars().all(|c| c == '-') {
            return None;
        }
        alignments.push(match (left, right) {
            (true, true) => Alignment::Center,
            (false, true) => Alignment::Right,
            _ => Alignment::Left,
        });
    }
    Some(alignments)
}

pub(super) fn split_table_row<'a>(line: &'a str) -> Vec<&'a str> {
    let trimmed = line.trim();
    let bytes = trimmed.as_bytes();
    let mut cells = Vec::new();
    let mut start = 0;
    let mut i = 0;
    let mut code_ticks = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => {
                i += 1;
                if i < bytes.len() {
                    let ch = trimmed[i..].chars().next().unwrap();
                    i += ch.len_utf8();
                }
            }
            b'`' => {
                let run = bytes[i..].iter().take_while(|&&b| b == b'`').count();
                if code_ticks == 0 {
                    code_ticks = run;
                } else if code_ticks == run {
                    code_ticks = 0;
                }
                i += run;
            }
            b'|' if code_ticks == 0 => {
                cells.push(&trimmed[start..i]);
                start = i + 1;
                i += 1;
            }
            _ => i += 1,
        }
    }
    cells.push(&trimmed[start..]);
    if trimmed.starts_with('|') && cells.first().is_some_and(|c| c.trim().is_empty()) {
        cells.remove(0);
    }
    if trimmed.ends_with('|') && cells.last().is_some_and(|c| c.trim().is_empty()) {
        cells.pop();
    }
    cells.into_iter().map(str::trim).collect()
}
