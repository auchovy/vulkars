// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 配置变量替换：`{env:VAR}` 与 `{file:path}`（对应 TS `ConfigVariable`）。
//!
//! 内核配置先尝试原始环境变量值，保持既有可解析配置的含义；只有原始值让
//! JSON/JSONC 失效（例如 Windows 路径中的反斜杠）时才转义后重试。服务端启动
//! 配置要求缺失文件直接报错，因此替换策略由 [`MissingFile`] 指定。

use std::fmt;
use std::path::{Path, PathBuf};

/// `{file:path}` 读取失败时的行为。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MissingFile {
    /// 读不到文件时按空串替换（内核配置）。
    Empty,
    /// 读不到文件时返回错误（服务端启动配置）。
    Error,
}

/// 读取 `{file:path}` 指向的文件失败。
#[derive(Debug)]
pub struct FileError {
    token: String,
    path: PathBuf,
    source: std::io::Error,
}

impl fmt::Display for FileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "read {} for {}: {}",
            self.path.display(),
            self.token,
            self.source
        )
    }
}

impl std::error::Error for FileError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.source)
    }
}

/// 对配置文本执行占位符替换；缺失引用替换为空串。
pub fn substitute(text: &str, dir: &Path) -> String {
    let raw =
        replace_files(&replace_env(text, false), Some(dir), MissingFile::Empty).unwrap_or_default();
    if !text.contains("{env:") || crate::config::jsonc::parse(&raw).is_ok() {
        return raw;
    }
    replace_files(&replace_env(text, true), Some(dir), MissingFile::Empty).unwrap_or_default()
}

/// 替换 `{env:NAME}`；`escape` 为真时把值转义为 JSON 字符串内容。
pub fn replace_env(text: &str, escape: bool) -> String {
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

/// 替换 `{file:path}`；整行注释里的占位符保持原样。
pub fn replace_files(
    text: &str,
    dir: Option<&Path>,
    missing: MissingFile,
) -> Result<String, FileError> {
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
        let path = resolve_path(&tail[..end], dir);
        match std::fs::read_to_string(&path) {
            Ok(content) => out.push_str(&escape_json_content(content.trim())),
            Err(_) if missing == MissingFile::Empty => {}
            Err(error) => {
                return Err(FileError {
                    token: token.to_string(),
                    path,
                    source: error,
                });
            }
        }
        rest = &rest[token_end..];
    }
    out.push_str(rest);
    Ok(out)
}

fn is_commented_line(prefix: &str) -> bool {
    let line_start = prefix.rfind('\n').map_or(0, |index| index + 1);
    prefix[line_start..].trim_start().starts_with("//")
}

/// 解析配置路径：`~` 展开到用户主目录，相对路径拼接到 `dir`。
pub fn resolve_path(raw: &str, dir: Option<&Path>) -> PathBuf {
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
        return path;
    }
    match dir {
        Some(dir) => dir.join(path),
        None => path,
    }
}

/// 用户主目录：依次读取 `HOME` 与 `USERPROFILE`。
pub fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

fn escape_json_content(value: &str) -> String {
    let quoted = serde_json::to_string(value).expect("serializing a string cannot fail");
    quoted[1..quoted.len() - 1].to_owned()
}
