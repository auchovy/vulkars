// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 行内语法解析：转义、代码跨度、强调、删除线、链接与自动链接。

use std::borrow::Cow;

use super::MAX_INLINE_DEPTH;
use super::ast::Inline;

pub(super) fn parse_inline<'a>(text: &'a str) -> Vec<Inline<'a>> {
    parse_inline_depth(text, 0)
}

fn parse_inline_depth<'a>(text: &'a str, depth: usize) -> Vec<Inline<'a>> {
    if depth >= MAX_INLINE_DEPTH {
        return vec![Inline::Text(Cow::Borrowed(text))];
    }
    let mut out = Vec::new();
    let mut plain_start = 0;
    let mut owned: Option<String> = None;
    let mut i = 0;
    while i < text.len() {
        let rest = &text[i..];
        let ch = rest.chars().next().unwrap();
        if ch == '\\' {
            let escaped = rest[1..]
                .chars()
                .next()
                .filter(|c| c.is_ascii_punctuation());
            if let Some(next) = escaped {
                let after = i + 1 + next.len_utf8();
                let buffer = match &mut owned {
                    Some(buffer) => {
                        buffer.push_str(&text[plain_start..i]);
                        buffer
                    }
                    None => owned.insert(String::from(&text[plain_start..i])),
                };
                buffer.push(next);
                plain_start = after;
                i = after;
                continue;
            }
        }
        if let Some((inline, end)) = parse_inline_at(text, i, depth) {
            flush_plain(&mut out, &mut owned, &text[plain_start..i]);
            out.push(inline);
            i = end;
            plain_start = end;
            continue;
        }
        let len = if matches!(ch, '`' | '*' | '_' | '~') {
            rest.bytes().take_while(|&b| b == ch as u8).count()
        } else {
            ch.len_utf8()
        };
        i += len;
    }
    flush_plain(&mut out, &mut owned, &text[plain_start..]);
    out
}

fn parse_inline_at<'a>(text: &'a str, index: usize, depth: usize) -> Option<(Inline<'a>, usize)> {
    let rest = &text[index..];
    let ch = rest.chars().next()?;
    match ch {
        '`' => {
            let run = rest.bytes().take_while(|&b| b == b'`').count();
            find_code_span(text, index, run)
                .map(|(content, end)| (Inline::Code(normalize_code_span(content)), end))
        }
        '*' | '_' | '~' => parse_emphasis(text, index, depth),
        '[' => parse_link(text, index, depth),
        '<' => parse_autolink(text, index),
        _ => None,
    }
}

fn flush_plain<'a>(out: &mut Vec<Inline<'a>>, owned: &mut Option<String>, slice: &'a str) {
    match owned.take() {
        Some(mut buffer) => {
            buffer.push_str(slice);
            if !buffer.is_empty() {
                out.push(Inline::Text(Cow::Owned(buffer)));
            }
        }
        None if !slice.is_empty() => {
            out.push(Inline::Text(Cow::Borrowed(slice)));
        }
        None => {}
    }
}

fn find_code_span<'a>(text: &'a str, start: usize, run: usize) -> Option<(&'a str, usize)> {
    let content_start = start + run;
    let mut pos = content_start;
    while pos < text.len() {
        if text.as_bytes()[pos] == b'`' {
            let len = text[pos..].bytes().take_while(|&b| b == b'`').count();
            if len == run {
                return Some((&text[content_start..pos], pos + run));
            }
            pos += len;
            continue;
        }
        let ch = text[pos..].chars().next()?;
        pos += ch.len_utf8();
    }
    None
}

fn has_wrapping_spaces(text: &str) -> bool {
    text.len() >= 2
        && text.starts_with(' ')
        && text.ends_with(' ')
        && text.chars().any(|c| c != ' ')
}

fn normalize_code_span<'a>(raw: &'a str) -> Cow<'a, str> {
    if !raw.contains('\n') {
        if has_wrapping_spaces(raw) {
            return Cow::Borrowed(&raw[1..raw.len() - 1]);
        }
        return Cow::Borrowed(raw);
    }
    let text = raw.replace('\n', " ");
    if has_wrapping_spaces(&text) {
        return Cow::Owned(text[1..text.len() - 1].to_owned());
    }
    Cow::Owned(text)
}

fn parse_emphasis<'a>(text: &'a str, start: usize, depth: usize) -> Option<(Inline<'a>, usize)> {
    let ch = text[start..].chars().next()?;
    if ch == '~' {
        let run = text[start..].bytes().take_while(|&b| b == b'~').count();
        if run < 2 {
            return None;
        }
        let content_start = start + 2;
        if !can_open(text, content_start) {
            return None;
        }
        let close = find_closer(text, content_start, '~', 2, false)?;
        let inner = parse_inline_depth(&text[content_start..close], depth + 1);
        return Some((Inline::Strike(inner), close + 2));
    }
    let marker = ch as u8;
    let run = text.as_bytes()[start..]
        .iter()
        .take_while(|&&byte| byte == marker)
        .count();
    let intraword_check = ch == '_';
    if intraword_check && preceded_by_alphanumeric(text, start) {
        return None;
    }
    let attempts: &[usize] = match run {
        0..=1 => &[1],
        2 => &[2, 1],
        _ => &[3, 2, 1],
    };
    for &len in attempts {
        let content_start = start + len;
        if !can_open(text, content_start) {
            continue;
        }
        let close = if len == 1 {
            find_single_closer(text, content_start, ch, intraword_check)
        } else {
            find_closer(text, content_start, ch, len, intraword_check)
        };
        let Some(close) = close else {
            continue;
        };
        if close <= content_start {
            continue;
        }
        let inner = parse_inline_depth(&text[content_start..close], depth + 1);
        let inline = if len >= 3 {
            Inline::Strong(vec![Inline::Emphasis(inner)])
        } else if len == 2 {
            Inline::Strong(inner)
        } else {
            Inline::Emphasis(inner)
        };
        return Some((inline, close + len));
    }
    None
}

fn can_open(text: &str, index: usize) -> bool {
    text.get(index..)
        .and_then(|rest| rest.chars().next())
        .is_some_and(|c| !c.is_whitespace())
}

fn preceded_by_alphanumeric(text: &str, index: usize) -> bool {
    text[..index]
        .chars()
        .next_back()
        .is_some_and(|c| c.is_alphanumeric())
}

fn find_closer(
    text: &str,
    from: usize,
    marker: char,
    len: usize,
    intraword_check: bool,
) -> Option<usize> {
    let mut pos = from;
    let mut prev = text[..from].chars().next_back();
    while pos < text.len() {
        let ch = text[pos..].chars().next()?;
        if ch == '\\' {
            pos += 1;
            if pos < text.len() {
                let escaped = text[pos..].chars().next()?;
                prev = Some(escaped);
                pos += escaped.len_utf8();
            } else {
                prev = Some(ch);
            }
            continue;
        }
        if ch == marker {
            let run = text[pos..]
                .bytes()
                .take_while(|&byte| byte == marker as u8)
                .count();
            if run >= len {
                let before_ok = prev.is_some_and(|c| !c.is_whitespace());
                let after_char = text[pos + len..].chars().next();
                let after_ok = !intraword_check || !after_char.is_some_and(|c| c.is_alphanumeric());
                if before_ok && after_ok && pos > from {
                    return Some(pos);
                }
            }
        }
        prev = Some(ch);
        pos += ch.len_utf8();
    }
    None
}

fn find_single_closer(
    text: &str,
    from: usize,
    marker: char,
    intraword_check: bool,
) -> Option<usize> {
    let mut pos = from;
    let mut prev = text[..from].chars().next_back();
    while pos < text.len() {
        let ch = text[pos..].chars().next()?;
        if ch == '\\' {
            pos += 1;
            if pos < text.len() {
                let escaped = text[pos..].chars().next()?;
                prev = Some(escaped);
                pos += escaped.len_utf8();
            } else {
                prev = Some(ch);
            }
            continue;
        }
        if ch == marker {
            let next = text[pos + 1..].chars().next();
            let single = prev != Some(marker) && next != Some(marker);
            if single {
                let before_ok = prev.is_some_and(|c| !c.is_whitespace());
                let after_ok = !intraword_check || !next.is_some_and(|c| c.is_alphanumeric());
                if before_ok && after_ok && pos > from {
                    return Some(pos);
                }
            }
        }
        prev = Some(ch);
        pos += ch.len_utf8();
    }
    None
}

fn parse_link<'a>(text: &'a str, start: usize, depth: usize) -> Option<(Inline<'a>, usize)> {
    let close = find_link_label_end(text, start + 1)?;
    if text[close + 1..].chars().next() != Some('(') {
        return None;
    }
    let end_paren = find_link_url_end(text, close + 2)?;
    let raw = text[close + 2..end_paren].trim();
    let url = if let Some(stripped) = raw.strip_prefix('<') {
        stripped.split('>').next().unwrap_or(stripped).trim()
    } else {
        raw.split_whitespace().next().unwrap_or("")
    };
    let label = &text[start + 1..close];
    let inner = parse_inline_depth(label, depth + 1);
    Some((
        Inline::Link {
            text: inner,
            url: url.to_owned(),
        },
        end_paren + 1,
    ))
}

fn find_link_label_end(text: &str, mut pos: usize) -> Option<usize> {
    let mut brackets = 0usize;
    while pos < text.len() {
        let ch = text[pos..].chars().next()?;
        match ch {
            '\\' => pos = skip_escaped(text, pos),
            '`' => {
                let run = text[pos..].bytes().take_while(|&b| b == b'`').count();
                if let Some((_, end)) = find_code_span(text, pos, run) {
                    pos = end;
                } else {
                    pos += run;
                }
            }
            '[' => {
                brackets += 1;
                pos += 1;
            }
            ']' => {
                if brackets == 0 {
                    return Some(pos);
                }
                brackets -= 1;
                pos += 1;
            }
            _ => pos += ch.len_utf8(),
        }
    }
    None
}

fn find_link_url_end(text: &str, mut pos: usize) -> Option<usize> {
    let mut parens = 0usize;
    while pos < text.len() {
        let ch = text[pos..].chars().next()?;
        match ch {
            '\\' => pos = skip_escaped(text, pos),
            '(' => {
                parens += 1;
                pos += 1;
            }
            ')' => {
                if parens == 0 {
                    return Some(pos);
                }
                parens -= 1;
                pos += 1;
            }
            _ => pos += ch.len_utf8(),
        }
    }
    None
}

fn skip_escaped(text: &str, pos: usize) -> usize {
    let mut next = pos + 1;
    if let Some(ch) = text[next..].chars().next() {
        next += ch.len_utf8();
    }
    next
}

fn starts_with_ignore_ascii_case(text: &str, prefix: &str) -> bool {
    text.as_bytes()
        .get(..prefix.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(prefix.as_bytes()))
}

fn parse_autolink<'a>(text: &'a str, start: usize) -> Option<(Inline<'a>, usize)> {
    let rest = &text[start + 1..];
    let end = rest.find('>')?;
    let inner = &rest[..end];
    if inner.is_empty() || inner.chars().any(|c| c.is_whitespace() || c == '<') {
        return None;
    }
    let end_offset = start + 1 + end + 1;
    if starts_with_ignore_ascii_case(inner, "http://")
        || starts_with_ignore_ascii_case(inner, "https://")
    {
        return Some((
            Inline::Link {
                text: vec![Inline::Text(Cow::Borrowed(inner))],
                url: inner.to_owned(),
            },
            end_offset,
        ));
    }
    if starts_with_ignore_ascii_case(inner, "mailto:") && inner.len() > 7 {
        let display = &inner[7..];
        return Some((
            Inline::Link {
                text: vec![Inline::Text(Cow::Borrowed(display))],
                url: inner.to_owned(),
            },
            end_offset,
        ));
    }
    None
}
