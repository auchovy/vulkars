// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 终端键盘输入与粘贴编码。
//!
//! 纯函数：输入来自 UI 的按键描述与终端模式，输出写入 PTY 的字节序列。

use crate::Modes;

/// 一次按键的语义描述，不依赖具体窗口系统。
#[derive(Clone, Copy, Debug, Default)]
pub struct KeyInput<'a> {
    /// 物理键位对应字符（例如 `a`、`enter`、`up`）。
    pub key: &'a str,
    /// 实际可输入的字符（例如 Option+s 产生 `ß`）。
    pub key_char: Option<&'a str>,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    /// macOS 的 Command 键；终端不把它当作 Meta 处理。
    pub meta: bool,
}

/// 把按键转换为发送给 PTY 的字节序列；返回 `None` 表示不消费该按键。
pub fn key_to_bytes(input: &KeyInput<'_>, modes: &Modes) -> Option<Vec<u8>> {
    if input.meta {
        return None;
    }

    match input.key {
        "up" => return Some(cursor_key(input, 'A', modes).into_bytes()),
        "down" => return Some(cursor_key(input, 'B', modes).into_bytes()),
        "right" => return Some(cursor_key(input, 'C', modes).into_bytes()),
        "left" => return Some(cursor_key(input, 'D', modes).into_bytes()),
        "home" => return Some(cursor_key(input, 'H', modes).into_bytes()),
        "end" => return Some(cursor_key(input, 'F', modes).into_bytes()),
        "pageup" => return Some(tilde_key(input, 5).into_bytes()),
        "pagedown" => return Some(tilde_key(input, 6).into_bytes()),
        "insert" => return Some(tilde_key(input, 2).into_bytes()),
        "delete" => return Some(tilde_key(input, 3).into_bytes()),
        "tab" => {
            if input.shift {
                return Some(b"\x1b[Z".to_vec());
            }
            return Some(prefix_alt(input.alt, b"\t".to_vec()));
        }
        "enter" | "return" => {
            return Some(prefix_alt(input.alt, b"\r".to_vec()));
        }
        "escape" => return Some(b"\x1b".to_vec()),
        "space" => {
            if input.ctrl {
                return Some(prefix_alt(input.alt, vec![0x00]));
            }
            return Some(prefix_alt(input.alt, b" ".to_vec()));
        }
        "backspace" => {
            return Some(prefix_alt(input.alt, b"\x7f".to_vec()));
        }
        key if function_key(key).is_some() => {
            let (code, final_byte) = function_key(key)?;
            let sequence = match (code, modifier_param(input)) {
                (None, None) => format!("\x1bO{final_byte}"),
                (None, Some(param)) => format!("\x1b[1;{param}{final_byte}"),
                (Some(code), None) => format!("\x1b[{code}~"),
                (Some(code), Some(param)) => format!("\x1b[{code};{param}~"),
            };
            return Some(sequence.into_bytes());
        }
        _ => {}
    }

    let text = input
        .key_char
        .filter(|text| !text.is_empty())
        .unwrap_or(input.key);
    if text.is_empty() {
        return None;
    }
    // 未识别的命名键（如 "capslock"）不是单字符，直接忽略。
    if input.key_char.is_none() && text.chars().count() != 1 {
        return None;
    }

    if input.ctrl {
        let byte = ctrl_byte(text.chars().next()?)?;
        return Some(prefix_alt(input.alt, vec![byte]));
    }

    Some(prefix_alt(input.alt, text.as_bytes().to_vec()))
}

/// 粘贴文本编码：bracketed 模式保留原文换行，否则把换行规范成回车。
pub fn encode_paste(text: &str, bracketed: bool) -> Vec<u8> {
    if bracketed {
        let mut bytes = Vec::with_capacity(text.len() + 12);
        bytes.extend_from_slice(b"\x1b[200~");
        bytes.extend_from_slice(text.as_bytes());
        bytes.extend_from_slice(b"\x1b[201~");
        return bytes;
    }
    let normalized = text.replace("\r\n", "\r").replace('\n', "\r");
    normalized.into_bytes()
}

/// CSI 修饰符参数（1 + Shift/Alt/Ctrl 位）；没有修饰时返回 `None`。
fn modifier_param(input: &KeyInput<'_>) -> Option<u8> {
    let mut bits = 0;
    if input.shift {
        bits |= 1;
    }
    if input.alt {
        bits |= 2;
    }
    if input.ctrl {
        bits |= 4;
    }
    (bits != 0).then_some(bits + 1)
}

fn prefix_alt(alt: bool, mut bytes: Vec<u8>) -> Vec<u8> {
    if alt {
        bytes.insert(0, 0x1b);
    }
    bytes
}

fn cursor_key(input: &KeyInput<'_>, letter: char, modes: &Modes) -> String {
    match modifier_param(input) {
        None if modes.app_cursor => format!("\x1bO{letter}"),
        None => format!("\x1b[{letter}"),
        Some(param) => format!("\x1b[1;{param}{letter}"),
    }
}

fn tilde_key(input: &KeyInput<'_>, code: u8) -> String {
    match modifier_param(input) {
        None => format!("\x1b[{code}~"),
        Some(param) => format!("\x1b[{code};{param}~"),
    }
}

/// 功能键返回 (`~` 前导数字, 终止字符)。
/// 仅 F1-F4 用 SS3 前缀（数字为 `None`），F5-F12 用 CSI 数字。
fn function_key(key: &str) -> Option<(Option<u8>, char)> {
    match key {
        "f1" => Some((None, 'P')),
        "f2" => Some((None, 'Q')),
        "f3" => Some((None, 'R')),
        "f4" => Some((None, 'S')),
        "f5" => Some((Some(15), '~')),
        "f6" => Some((Some(17), '~')),
        "f7" => Some((Some(18), '~')),
        "f8" => Some((Some(19), '~')),
        "f9" => Some((Some(20), '~')),
        "f10" => Some((Some(21), '~')),
        "f11" => Some((Some(23), '~')),
        "f12" => Some((Some(24), '~')),
        _ => None,
    }
}

fn ctrl_byte(ch: char) -> Option<u8> {
    let ch = ch.to_ascii_lowercase();
    match ch {
        '@' | ' ' => Some(0x00),
        'a'..='z' => Some(ch as u8 - b'a' + 1),
        '[' => Some(0x1b),
        '\\' => Some(0x1c),
        ']' => Some(0x1d),
        '^' => Some(0x1e),
        '_' => Some(0x1f),
        '?' => Some(0x7f),
        _ => None,
    }
}
