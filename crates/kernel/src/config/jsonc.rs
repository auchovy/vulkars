// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! JSONC 读写：容忍注释与尾逗号的解析，以及保留文档其余内容的节点级编辑。
//!
//! 对应 TS `jsonc-parser` 的 `parse` 与局部 `modify`：更新配置时只改动目标节点，
//! 不让无关字段与注释经过解码再重编码。

use serde_json::{Map, Value};

/// 解析 JSONC 文档；注释与尾逗号会被忽略。
pub(crate) fn parse(text: &str) -> Result<Value, String> {
    let cleaned = strip(text);
    serde_json::from_str(&cleaned).map_err(|error| format!("invalid JSONC: {error}"))
}

/// 去掉行注释、块注释与尾逗号，保留字符串内容。
fn strip(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut index = 0;
    let mut copy_start = 0;
    let mut in_string = false;
    while index < bytes.len() {
        let byte = bytes[index];
        if in_string {
            if byte == b'\\' {
                index += 2;
                continue;
            }
            if byte == b'"' {
                in_string = false;
            }
            index += 1;
            continue;
        }
        match byte {
            b'"' => {
                in_string = true;
                index += 1;
            }
            b'/' if bytes.get(index + 1) == Some(&b'/') => {
                out.push_str(&text[copy_start..index]);
                index += 2;
                while index < bytes.len() && bytes[index] != b'\n' {
                    index += 1;
                }
                copy_start = index;
            }
            b'/' if bytes.get(index + 1) == Some(&b'*') => {
                out.push_str(&text[copy_start..index]);
                index += 2;
                while index + 1 < bytes.len()
                    && !(bytes[index] == b'*' && bytes[index + 1] == b'/')
                {
                    index += 1;
                }
                index = (index + 2).min(bytes.len());
                copy_start = index;
            }
            _ => index += 1,
        }
    }
    out.push_str(&text[copy_start..]);
    remove_trailing_commas(&out)
}

fn remove_trailing_commas(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut index = 0;
    let mut copy_start = 0;
    let mut in_string = false;
    while index < bytes.len() {
        let byte = bytes[index];
        if in_string {
            if byte == b'\\' {
                index += 2;
                continue;
            }
            if byte == b'"' {
                in_string = false;
            }
            index += 1;
            continue;
        }
        match byte {
            b'"' => {
                in_string = true;
                index += 1;
            }
            b',' => {
                let mut lookahead = index + 1;
                while lookahead < bytes.len() && bytes[lookahead].is_ascii_whitespace() {
                    lookahead += 1;
                }
                if matches!(bytes.get(lookahead), Some(b'}' | b']')) {
                    out.push_str(&text[copy_start..index]);
                    copy_start = index + 1;
                }
                index += 1;
            }
            _ => index += 1,
        }
    }
    out.push_str(&text[copy_start..]);
    out
}

/// 带源码区间的 JSONC 文档；用于精确地替换或增删成员。
#[derive(Clone, Debug)]
pub(crate) struct Document {
    text: String,
    root: Node,
}

#[derive(Clone, Debug)]
struct Node {
    start: usize,
    end: usize,
    kind: NodeKind,
}

#[derive(Clone, Debug)]
enum NodeKind {
    Object(Vec<Member>),
    Array(Vec<Node>),
    Scalar(Value),
}

#[derive(Clone, Debug)]
struct Member {
    key: String,
    key_start: usize,
    value: Node,
    comma: Option<usize>,
}

impl Document {
    pub(crate) fn new(text: &str) -> Result<Self, String> {
        let mut parser = Parser::new(text);
        let root = parser.parse_value()?;
        parser.skip_ws();
        if parser.pos != text.len() {
            return Err(format!("unexpected trailing content at {}", parser.pos));
        }
        Ok(Self {
            text: text.to_owned(),
            root,
        })
    }

    pub(crate) fn value(&self) -> Value {
        node_value(&self.root)
    }

    pub(crate) fn text(&self) -> &str {
        &self.text
    }

    /// 设置指定路径对象里的成员；缺失的对象路径会按需创建为空对象。
    pub(crate) fn set_member(
        &mut self,
        path: &[&str],
        key: &str,
        value: &Value,
    ) -> Result<(), String> {
        self.ensure_object(path)?;
        let edit = self.plan_set(path, key, value)?;
        self.apply(edit)
    }

    /// 删除指定路径对象里的成员；不存在时幂等成功。
    pub(crate) fn remove_member(&mut self, path: &[&str], key: &str) -> Result<(), String> {
        let Some(edit) = self.plan_remove(path, key)? else {
            return Ok(());
        };
        self.apply(edit)
    }

    fn ensure_object(&mut self, path: &[&str]) -> Result<(), String> {
        let (Some((last, prefix)), false, false) = (
            path.split_last(),
            path.is_empty(),
            node_at(&self.root, path).is_some_and(|node| matches!(node.kind, NodeKind::Object(_))),
        ) else {
            return Ok(());
        };
        self.set_member(prefix, last, &Value::Object(Map::new()))?;
        let exists = node_at(&self.root, path)
            .is_some_and(|node| matches!(node.kind, NodeKind::Object(_)));
        if exists {
            Ok(())
        } else {
            Err(format!("config path `{}` is not an object", path.join(".")))
        }
    }

    fn apply(&mut self, edit: Edit) -> Result<(), String> {
        let mut text = self.text.clone();
        text.replace_range(edit.start..edit.end, &edit.replacement);
        *self = Self::new(&text)?;
        Ok(())
    }

    fn plan_set(&self, path: &[&str], key: &str, value: &Value) -> Result<Edit, String> {
        let node = node_at(&self.root, path)
            .ok_or_else(|| format!("config path `{}` is missing", path.join(".")))?;
        let NodeKind::Object(members) = &node.kind else {
            return Err(format!("config path `{}` is not an object", path.join(".")));
        };
        let quoted = serde_json::to_string(key).map_err(|error| error.to_string())?;
        if let Some(member) = members.iter().find(|member| member.key == key) {
            let indent = line_indent(&self.text, member.key_start);
            return Ok(Edit {
                start: member.value.start,
                end: member.value.end,
                replacement: format_json(value, &indent),
            });
        }
        let multiline = self.text[node.start..node.end].contains('\n');
        let Some(last) = members.last() else {
            let line_indent = line_indent(&self.text, node.start);
            let replacement = if multiline {
                let member_indent = format!("{line_indent}  ");
                format!(
                    "\n{member_indent}{quoted}: {}\n{line_indent}",
                    format_json(value, &member_indent)
                )
            } else {
                format!("{quoted}: {}", format_json(value, ""))
            };
            return Ok(Edit {
                start: node.end - 1,
                end: node.end - 1,
                replacement,
            });
        };
        let indent = line_indent(&self.text, last.key_start);
        let formatted = format_json(value, &indent);
        match last.comma {
            Some(comma) => {
                let separator = if multiline { "\n" } else { " " };
                let trailing = if multiline { "," } else { "," };
                Ok(Edit {
                    start: comma + 1,
                    end: comma + 1,
                    replacement: format!("{separator}{indent}{quoted}: {formatted}{trailing}"),
                })
            }
            None => {
                let separator = if multiline {
                    format!(",\n{indent}")
                } else {
                    ", ".to_owned()
                };
                Ok(Edit {
                    start: last.value.end,
                    end: last.value.end,
                    replacement: format!("{separator}{quoted}: {formatted}"),
                })
            }
        }
    }

    fn plan_remove(&self, path: &[&str], key: &str) -> Result<Option<Edit>, String> {
        let Some(node) = node_at(&self.root, path) else {
            return Ok(None);
        };
        let NodeKind::Object(members) = &node.kind else {
            return Ok(None);
        };
        let Some(index) = members.iter().position(|member| member.key == key) else {
            return Ok(None);
        };
        let member = &members[index];
        let range = if members.len() == 1 {
            let end = member
                .comma
                .map_or(member.value.end, |comma| comma + 1);
            (member.key_start, end)
        } else if index + 1 < members.len() {
            let end = member
                .comma
                .map_or(member.value.end, |comma| comma + 1);
            (member.key_start, end)
        } else {
            let previous = &members[index - 1];
            let start = previous.comma.unwrap_or(previous.value.end);
            let end = member
                .comma
                .map_or(member.value.end, |comma| comma + 1);
            (start, end)
        };
        Ok(Some(Edit {
            start: range.0,
            end: range.1,
            replacement: String::new(),
        }))
    }
}

struct Edit {
    start: usize,
    end: usize,
    replacement: String,
}

fn node_at<'a>(node: &'a Node, path: &[&str]) -> Option<&'a Node> {
    path.iter()
        .try_fold(node, |current, key| object_member(current, key).map(|member| &member.value))
}

fn object_member<'a>(node: &'a Node, key: &str) -> Option<&'a Member> {
    match &node.kind {
        NodeKind::Object(members) => members.iter().rev().find(|member| member.key == key),
        _ => None,
    }
}

fn node_value(node: &Node) -> Value {
    match &node.kind {
        NodeKind::Object(members) => {
            let mut object = Map::new();
            for member in members {
                object.insert(member.key.clone(), node_value(&member.value));
            }
            Value::Object(object)
        }
        NodeKind::Array(nodes) => Value::Array(nodes.iter().map(node_value).collect()),
        NodeKind::Scalar(value) => value.clone(),
    }
}

fn line_indent(text: &str, offset: usize) -> String {
    let line_start = text[..offset].rfind('\n').map_or(0, |index| index + 1);
    text[line_start..offset]
        .chars()
        .take_while(|ch| *ch == ' ' || *ch == '\t')
        .collect()
}

fn format_json(value: &Value, indent: &str) -> String {
    let pretty = serde_json::to_string_pretty(value).unwrap_or_else(|_| "null".to_owned());
    pretty
        .lines()
        .enumerate()
        .map(|(index, line)| {
            if index == 0 {
                line.to_owned()
            } else {
                format!("{indent}{line}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

struct Parser<'a> {
    text: &'a str,
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn new(text: &'a str) -> Self {
        Self {
            text,
            bytes: text.as_bytes(),
            pos: 0,
        }
    }

    fn skip_ws(&mut self) {
        loop {
            while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_whitespace() {
                self.pos += 1;
            }
            if self.bytes.get(self.pos..self.pos + 2) == Some(b"//") {
                self.pos += 2;
                while self.pos < self.bytes.len() && self.bytes[self.pos] != b'\n' {
                    self.pos += 1;
                }
                continue;
            }
            if self.bytes.get(self.pos..self.pos + 2) == Some(b"/*") {
                self.pos += 2;
                while self.pos + 1 < self.bytes.len()
                    && !(self.bytes[self.pos] == b'*' && self.bytes[self.pos + 1] == b'/')
                {
                    self.pos += 1;
                }
                self.pos = (self.pos + 2).min(self.bytes.len());
                continue;
            }
            break;
        }
    }

    fn parse_value(&mut self) -> Result<Node, String> {
        self.skip_ws();
        match self.bytes.get(self.pos) {
            Some(b'{') => self.parse_object(),
            Some(b'[') => self.parse_array(),
            Some(b'"') => self.parse_string_node(),
            Some(b't' | b'f' | b'n') => self.parse_literal(),
            Some(b'-' | b'0'..=b'9') => self.parse_number(),
            Some(byte) => Err(format!(
                "unexpected character `{}` at {}",
                *byte as char, self.pos
            )),
            None => Err("unexpected end of config".to_owned()),
        }
    }

    fn parse_object(&mut self) -> Result<Node, String> {
        let start = self.pos;
        self.pos += 1;
        let mut members = Vec::new();
        loop {
            self.skip_ws();
            match self.bytes.get(self.pos) {
                Some(b'}') => {
                    self.pos += 1;
                    break;
                }
                Some(b'"') => {}
                _ => return Err(format!("expected object key at {}", self.pos)),
            }
            let key_start = self.pos;
            let key = self.parse_string_literal()?;
            self.skip_ws();
            if self.bytes.get(self.pos) != Some(&b':') {
                return Err(format!("expected `:` at {}", self.pos));
            }
            self.pos += 1;
            let value = self.parse_value()?;
            self.skip_ws();
            let comma = if self.bytes.get(self.pos) == Some(&b',') {
                let at = self.pos;
                self.pos += 1;
                Some(at)
            } else {
                None
            };
            members.push(Member {
                key,
                key_start,
                value,
                comma,
            });
            if comma.is_none() {
                self.skip_ws();
                if self.bytes.get(self.pos) == Some(&b'}') {
                    self.pos += 1;
                    break;
                }
                return Err(format!("expected `,` or `}}` at {}", self.pos));
            }
        }
        Ok(Node {
            start,
            end: self.pos,
            kind: NodeKind::Object(members),
        })
    }

    fn parse_array(&mut self) -> Result<Node, String> {
        let start = self.pos;
        self.pos += 1;
        let mut items = Vec::new();
        loop {
            self.skip_ws();
            if self.bytes.get(self.pos) == Some(&b']') {
                self.pos += 1;
                break;
            }
            items.push(self.parse_value()?);
            self.skip_ws();
            match self.bytes.get(self.pos) {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    break;
                }
                _ => return Err(format!("expected `,` or `]` at {}", self.pos)),
            }
        }
        Ok(Node {
            start,
            end: self.pos,
            kind: NodeKind::Array(items),
        })
    }

    fn parse_string_node(&mut self) -> Result<Node, String> {
        let start = self.pos;
        let value = self.parse_string_literal()?;
        Ok(Node {
            start,
            end: self.pos,
            kind: NodeKind::Scalar(Value::String(value)),
        })
    }

    fn parse_string_literal(&mut self) -> Result<String, String> {
        let start = self.pos;
        if self.bytes.get(self.pos) != Some(&b'"') {
            return Err(format!("expected string at {}", self.pos));
        }
        self.pos += 1;
        while self.pos < self.bytes.len() {
            match self.bytes[self.pos] {
                b'\\' => self.pos += 2,
                b'"' => {
                    self.pos += 1;
                    return serde_json::from_str(&self.text[start..self.pos])
                        .map_err(|error| format!("invalid string at {start}: {error}"));
                }
                _ => self.pos += 1,
            }
        }
        Err(format!("unterminated string at {start}"))
    }

    fn parse_literal(&mut self) -> Result<Node, String> {
        let start = self.pos;
        while self.pos < self.bytes.len()
            && !matches!(
                self.bytes[self.pos],
                b',' | b'}' | b']' | b'/' | b' ' | b'\t' | b'\r' | b'\n'
            )
        {
            self.pos += 1;
        }
        let value: Value = serde_json::from_str(&self.text[start..self.pos])
            .map_err(|error| format!("invalid literal at {start}: {error}"))?;
        Ok(Node {
            start,
            end: self.pos,
            kind: NodeKind::Scalar(value),
        })
    }

    fn parse_number(&mut self) -> Result<Node, String> {
        self.parse_literal()
    }
}
