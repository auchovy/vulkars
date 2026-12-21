// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use crate::servers::registry::{parse_url, server_address};

fn code_valid(code: &str) -> bool {
    !code.is_empty()
        && code
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-'))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PairingLink {
    pub urls: Vec<String>,
    pub code: String,
}

#[derive(Debug, PartialEq)]
enum JsonValue {
    Null,
    Bool(bool),
    Number,
    String(String),
    Array(Vec<JsonValue>),
    Object(Vec<(String, JsonValue)>),
}

struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn new(input: &'a str) -> Self {
        Self {
            bytes: input.as_bytes(),
            pos: 0,
        }
    }

    fn parse(mut self) -> Option<JsonValue> {
        self.skip_ws();
        let value = self.parse_value()?;
        self.skip_ws();
        (self.pos == self.bytes.len()).then_some(value)
    }

    fn skip_ws(&mut self) {
        while matches!(
            self.bytes.get(self.pos),
            Some(b' ' | b'\t' | b'\n' | b'\r')
        ) {
            self.pos += 1;
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn parse_value(&mut self) -> Option<JsonValue> {
        self.skip_ws();

        match self.peek()? {
            b'{' => self.parse_object(),
            b'[' => self.parse_array(),
            b'"' => self.parse_string().map(JsonValue::String),
            b't' => {
                self.expect_literal("true")?;
                Some(JsonValue::Bool(true))
            }
            b'f' => {
                self.expect_literal("false")?;
                Some(JsonValue::Bool(false))
            }
            b'n' => {
                self.expect_literal("null")?;
                Some(JsonValue::Null)
            }
            b'-' | b'0'..=b'9' => {
                self.parse_number()?;
                Some(JsonValue::Number)
            }
            _ => None,
        }
    }

    fn expect_literal(&mut self, literal: &str) -> Option<()> {
        if self.bytes[self.pos..].starts_with(literal.as_bytes()) {
            self.pos += literal.len();
            Some(())
        } else {
            None
        }
    }

    fn parse_object(&mut self) -> Option<JsonValue> {
        self.pos += 1;
        let mut entries = Vec::new();
        self.skip_ws();

        if self.peek() == Some(b'}') {
            self.pos += 1;

            return Some(JsonValue::Object(entries));
        }

        loop {
            self.skip_ws();

            if self.peek() != Some(b'"') {
                return None;
            }

            let key = self.parse_string()?;
            self.skip_ws();

            if self.peek() != Some(b':') {
                return None;
            }

            self.pos += 1;
            let value = self.parse_value()?;
            entries.push((key, value));
            self.skip_ws();

            match self.peek()? {
                b',' => self.pos += 1,
                b'}' => {
                    self.pos += 1;
                    return Some(JsonValue::Object(entries));
                }
                _ => return None,
            }
        }
    }

    fn parse_array(&mut self) -> Option<JsonValue> {
        self.pos += 1;
        let mut items = Vec::new();
        self.skip_ws();

        if self.peek() == Some(b']') {
            self.pos += 1;

            return Some(JsonValue::Array(items));
        }

        loop {
            items.push(self.parse_value()?);
            self.skip_ws();

            match self.peek()? {
                b',' => self.pos += 1,
                b']' => {
                    self.pos += 1;
                    return Some(JsonValue::Array(items));
                }
                _ => return None,
            }
        }
    }

    fn parse_string(&mut self) -> Option<String> {
        if self.peek() != Some(b'"') {
            return None;
        }

        self.pos += 1;
        let mut out = String::new();

        while self.pos < self.bytes.len() {
            let byte = self.bytes[self.pos];
            self.pos += 1;

            match byte {
                b'"' => return Some(out),
                b'\\' => {
                    let escape = *self.bytes.get(self.pos)?;
                    self.pos += 1;

                    match escape {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{0008}'),
                        b'f' => out.push('\u{000c}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let code = self.parse_hex4()?;

                            if (0xD800..=0xDBFF).contains(&code)
                                && self.bytes.get(self.pos) == Some(&b'\\')
                                && self.bytes.get(self.pos + 1) == Some(&b'u')
                            {
                                let saved = self.pos;
                                self.pos += 2;
                                let low = self.parse_hex4()?;

                                if (0xDC00..=0xDFFF).contains(&low) {
                                    let combined = 0x10000
                                        + ((u32::from(code) - 0xD800) << 10)
                                        + (u32::from(low) - 0xDC00);
                                    out.push(char::from_u32(combined)?);
                                } else {
                                    self.pos = saved;
                                    out.push('\u{FFFD}');
                                }
                            } else {
                                out.push(
                                    char::from_u32(u32::from(code)).unwrap_or('\u{FFFD}'),
                                );
                            }
                        }
                        _ => return None,
                    }
                }
                0x00..=0x1F => return None,
                _ => {
                    let start = self.pos - 1;
                    let width = utf8_width(byte)?;

                    if start + width > self.bytes.len() {
                        return None;
                    }

                    let text = std::str::from_utf8(&self.bytes[start..start + width]).ok()?;
                    out.push_str(text);
                    self.pos = start + width;
                }
            }
        }

        None
    }

    fn parse_hex4(&mut self) -> Option<u16> {
        let end = self.pos + 4;

        if end > self.bytes.len() {
            return None;
        }

        let text = std::str::from_utf8(&self.bytes[self.pos..end]).ok()?;
        let value = u16::from_str_radix(text, 16).ok()?;
        self.pos = end;
        Some(value)
    }

    fn parse_number(&mut self) -> Option<()> {
        let start = self.pos;

        if self.peek() == Some(b'-') {
            self.pos += 1;
        }

        match self.peek()? {
            b'0' => self.pos += 1,
            b'1'..=b'9' => {
                while self.peek().is_some_and(|byte| byte.is_ascii_digit()) {
                    self.pos += 1;
                }
            }
            _ => return None,
        }

        if self.peek() == Some(b'.') {
            self.pos += 1;

            if !self.peek().is_some_and(|byte| byte.is_ascii_digit()) {
                return None;
            }

            while self.peek().is_some_and(|byte| byte.is_ascii_digit()) {
                self.pos += 1;
            }
        }

        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.pos += 1;

            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }

            if !self.peek().is_some_and(|byte| byte.is_ascii_digit()) {
                return None;
            }

            while self.peek().is_some_and(|byte| byte.is_ascii_digit()) {
                self.pos += 1;
            }
        }

        (self.pos > start).then_some(())
    }
}

fn utf8_width(lead: u8) -> Option<usize> {
    match lead {
        0x00..=0x7F => Some(1),
        0xC0..=0xDF => Some(2),
        0xE0..=0xEF => Some(3),
        0xF0..=0xF7 => Some(4),
        _ => None,
    }
}

fn decode_pairing_payload(payload: &str) -> Option<(String, Vec<String>)> {
    let JsonValue::Object(entries) = JsonParser::new(payload).parse()? else {
        return None;
    };
    let mut code = None;
    let mut urls = None;

    for (key, value) in entries {
        match key.as_str() {
            "code" => match value {
                JsonValue::String(text) => code = Some(text),
                _ => return None,
            },
            "urls" => match value {
                JsonValue::Array(items) => {
                    let mut list = Vec::new();

                    for item in items {
                        let JsonValue::String(text) = item else {
                            return None;
                        };

                        list.push(text);
                    }

                    urls = Some(list);
                }
                _ => return None,
            },
            _ => {}
        }
    }

    Some((code?, urls?))
}

/// 解析 `vulkara pair` 链接或二维码中的 `{"code","urls"}` 负载。
pub fn pairing_link(value: &str) -> Option<PairingLink> {
    let trimmed = value.trim();

    if trimmed.starts_with('{') {
        let (code, urls) = decode_pairing_payload(trimmed)?;

        if !code_valid(&code) {
            return None;
        }

        let mut seen = std::collections::HashSet::new();
        let mut addresses = Vec::new();

        for url in urls {
            if !seen.insert(url.clone()) {
                continue;
            }

            addresses.push(server_address(&url)?);
        }

        if addresses.is_empty() {
            return None;
        }

        return Some(PairingLink {
            urls: addresses,
            code,
        });
    }

    let url = parse_url(trimmed)?;

    if url.scheme != "http" && url.scheme != "https" {
        return None;
    }

    let code = url.path.strip_prefix("/auth/connect/")?;

    if code.is_empty() || code.contains('/') || !code_valid(code) {
        return None;
    }

    let address = server_address(&url.origin())?;

    Some(PairingLink {
        urls: vec![address],
        code: code.to_string(),
    })
}

/// 在配对链接输入框里直接输入的服务器地址：仅允许无路径的主机。
pub fn bare_server_address(value: &str) -> Option<String> {
    let address = server_address(value)?;
    let url = parse_url(&address)?;

    if url.path != "/" {
        return None;
    }

    let hostname = url.hostname();

    if hostname != "localhost"
        && !hostname.contains('.')
        && !hostname.starts_with('[')
        && url.port.is_none()
    {
        return None;
    }

    Some(address)
}

/// 旧版一次性凭据链接：`/connect#<credentials>` 或 `/connect?data=<credentials>`。
pub fn legacy_pairing_link(value: &str) -> bool {
    let Some(url) = parse_url(value.trim()) else {
        return false;
    };

    if url.scheme != "http" && url.scheme != "https" {
        return false;
    }

    url.path == "/connect"
        && (url.fragment.as_ref().is_some_and(|hash| hash.len() > 1)
            || url.query_is("data"))
}

fn is_ipv4_loopback(host: &str) -> bool {
    let parts = host.split('.').collect::<Vec<_>>();

    parts.len() == 4
        && parts[0] == "127"
        && parts[1..]
            .iter()
            .all(|part| !part.is_empty() && part.chars().all(|ch| ch.is_ascii_digit()))
}

/// HTTPS 页面连接非 loopback 的明文 HTTP 服务器会被浏览器拦截。
pub fn is_mixed_content(page: &str, address: &str) -> bool {
    let Some(page) = parse_url(page.trim()) else {
        return false;
    };

    if page.scheme != "https" {
        return false;
    }

    let Some(normalized) = server_address(address) else {
        return false;
    };
    let Some(url) = parse_url(&normalized) else {
        return false;
    };

    if url.scheme != "http" {
        return false;
    }

    let host = url.hostname().trim_end_matches('.');

    !(host == "localhost"
        || host.ends_with(".localhost")
        || host == "[::1]"
        || is_ipv4_loopback(host))
}
