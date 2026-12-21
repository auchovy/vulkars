// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 配置变量替换：`{env:VAR}` 与 `{file:path}`（对应 TS `ConfigVariable`）。
//!
//! 先尝试原始环境变量值，保持既有可解析配置的含义；只有原始值让 JSON/JSONC
//! 失效（例如 Windows 路径中的反斜杠）时才转义后重试。缺失引用替换为空串。

use std::path::{Path, PathBuf};

/// 对配置文本执行占位符替换。
pub(crate) fn substitute(text: &str, source: &str, dir: &Path) -> String {
    let raw = substitute_files(text, source, dir);
    if !text.contains("{env:") || crate::config::jsonc::parse(&raw).is_ok() {
        return raw;
    }
    substitute_files_escaped(text, source, dir)
}

/// 原始环境变量替换后再替换文件引用（文件内容始终按 JSON 字符串转义）。
fn substitute_files(text: &str, source: &str, dir: &Path) -> String {
    let expanded = substitute_env(text, false);
    substitute_file_tokens(&expanded, source, dir)
}

/// 环境变量值转义为 JSON 字符串内容后再替换文件引用。
fn substitute_files_escaped(text: &str, source: &str, dir: &Path) -> String {
    let expanded = substitute_env(text, true);
    substitute_file_tokens(&expanded, source, dir)
}

fn substitute_env(text: &str, escape: bool) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("{env:") {
        let tail = &rest[start + "{env:".len()..];
        let Some(end) = tail.find('}') else {
            break;
        };
        let name = &tail[..end];
        if name.is_empty() {
            out.push_str(&rest[..start + "{env:".len()]);
            rest = tail;
            continue;
        }
        out.push_str(&rest[..start]);
        let value = std::env::var(name).unwrap_or_default();
        if escape {
            out.push_str(&escape_json_content(&value));
        } else {
            out.push_str(&value);
        }
        rest = &tail[end + 1..];
    }
    out.push_str(rest);
    out
}

fn substitute_file_tokens(text: &str, _source: &str, dir: &Path) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("{file:") {
        let tail = &rest[start + "{file:".len()..];
        let Some(end) = tail.find('}') else {
            break;
        };
        let token_end = start + "{file:".len() + end + 1;
        let token = &rest[start..token_end];
        out.push_str(&rest[..start]);
        if is_commented_line(&rest[..start]) {
            out.push_str(token);
            rest = &rest[token_end..];
            continue;
        }
        let raw_path = &tail[..end];
        let path = resolve_path(raw_path, dir);
        let content = std::fs::read_to_string(&path).unwrap_or_default();
        out.push_str(&escape_json_content(content.trim()));
        rest = &rest[token_end..];
    }
    out.push_str(rest);
    out
}

fn is_commented_line(prefix: &str) -> bool {
    let line_start = prefix.rfind('\n').map_or(0, |index| index + 1);
    prefix[line_start..].trim_start().starts_with("//")
}

fn resolve_path(raw: &str, dir: &Path) -> PathBuf {
    if let Some(rest) = raw.strip_prefix("~/").or_else(|| raw.strip_prefix("~\\")) {
        if let Some(home) = home_dir() {
            return home.join(rest);
        }
    }
    if raw == "~" {
        if let Some(home) = home_dir() {
            return home;
        }
    }
    let path = PathBuf::from(raw);
    if path.is_absolute() {
        path
    } else {
        dir.join(path)
    }
}

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

fn escape_json_content(value: &str) -> String {
    let quoted = serde_json::to_string(value).expect("serializing a string cannot fail");
    quoted[1..quoted.len() - 1].to_owned()
}
