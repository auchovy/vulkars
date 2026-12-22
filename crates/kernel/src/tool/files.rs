// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 文件工具：read、write、edit。

use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::{Value, json};

use crate::error::KernelError;
use crate::tool::{ToolDefinition, blocking, parse_args, path_error, resolve_path};

const DEFAULT_READ_LINES: u64 = 2000;

#[derive(Deserialize)]
struct ReadArgs {
    path: String,
    offset: Option<u64>,
    limit: Option<u64>,
}

#[derive(Deserialize)]
struct WriteArgs {
    path: String,
    content: String,
}

#[derive(Deserialize)]
struct EditArgs {
    path: String,
    old_string: String,
    new_string: String,
}

pub(super) fn read_definition() -> ToolDefinition {
    ToolDefinition {
        name: "read".to_owned(),
        description: "Read a UTF-8 text file and return its content with 1-based line numbers (`<line>| <content>`). Use offset and limit to read large files in sections.".to_owned(),
        parameters: json!({
            "type": "object",
            "properties": {
                "path": {
                    "type": "string",
                    "description": "Path to the text file to read."
                },
                "offset": {
                    "type": "integer",
                    "minimum": 1,
                    "description": "1-based line number to start reading from (default 1)."
                },
                "limit": {
                    "type": "integer",
                    "minimum": 1,
                    "description": "Maximum number of lines to return (default 2000, capped at 2000)."
                }
            },
            "required": ["path"]
        }),
    }
}

pub(super) fn write_definition() -> ToolDefinition {
    ToolDefinition {
        name: "write".to_owned(),
        description: "Write a UTF-8 text file, creating missing parent directories and overwriting any existing file. Use edit for partial changes.".to_owned(),
        parameters: json!({
            "type": "object",
            "properties": {
                "path": {
                    "type": "string",
                    "description": "Path of the file to write."
                },
                "content": {
                    "type": "string",
                    "description": "Full text content to write."
                }
            },
            "required": ["path", "content"]
        }),
    }
}

pub(super) fn edit_definition() -> ToolDefinition {
    ToolDefinition {
        name: "edit".to_owned(),
        description: "Replace an exact text occurrence in a file. old_string must occur exactly once; otherwise the edit fails.".to_owned(),
        parameters: json!({
            "type": "object",
            "properties": {
                "path": {
                    "type": "string",
                    "description": "File to edit."
                },
                "old_string": {
                    "type": "string",
                    "description": "Exact text to find and replace (must occur exactly once)."
                },
                "new_string": {
                    "type": "string",
                    "description": "Text to replace old_string with."
                }
            },
            "required": ["path", "old_string", "new_string"]
        }),
    }
}

pub(super) async fn read(cwd: PathBuf, arguments: Value) -> Result<String, KernelError> {
    let args: ReadArgs = parse_args("read", arguments)?;
    blocking(move || read_file(&cwd, &args)).await
}

pub(super) async fn write(cwd: PathBuf, arguments: Value) -> Result<String, KernelError> {
    let args: WriteArgs = parse_args("write", arguments)?;
    blocking(move || write_file(&cwd, &args)).await
}

pub(super) async fn edit(cwd: PathBuf, arguments: Value) -> Result<String, KernelError> {
    let args: EditArgs = parse_args("edit", arguments)?;
    blocking(move || edit_file(&cwd, &args)).await
}

fn read_file(cwd: &Path, args: &ReadArgs) -> Result<String, KernelError> {
    let path = resolve_path(cwd, &args.path)?;
    let bytes = fs::read(&path).map_err(|error| path_error("read", &path, error))?;
    let content = decode_text(bytes, &path)?;
    let lines: Vec<&str> = content.lines().collect();
    let total = lines.len();
    if total == 0 {
        return Ok(String::new());
    }
    let start = args.offset.unwrap_or(1).max(1);
    if start > total as u64 {
        return Err(KernelError::InvalidRequest(format!(
            "offset {start} is out of range for `{}` ({total} lines)",
            path.display()
        )));
    }
    let limit = match args.limit {
        Some(0) | None => DEFAULT_READ_LINES,
        Some(limit) => limit.min(DEFAULT_READ_LINES),
    };
    let start_index = (start - 1) as usize;
    let end = start_index.saturating_add(limit as usize).min(total);
    let mut output = lines[start_index..end]
        .iter()
        .enumerate()
        .map(|(index, line)| format!("{}| {line}", start + index as u64))
        .collect::<Vec<_>>()
        .join("\n");
    if end < total {
        output.push_str(&format!(
            "\n\n(truncated: showing lines {start}-{end} of {total}; use `offset` to read more)"
        ));
    }
    Ok(output)
}

fn write_file(cwd: &Path, args: &WriteArgs) -> Result<String, KernelError> {
    let path = resolve_path(cwd, &args.path)?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| path_error("create directory for", &path, error))?;
    }
    fs::write(&path, args.content.as_bytes()).map_err(|error| path_error("write", &path, error))?;
    Ok(format!(
        "Wrote {} bytes to {}",
        args.content.len(),
        path.display()
    ))
}

fn edit_file(cwd: &Path, args: &EditArgs) -> Result<String, KernelError> {
    if args.old_string.is_empty() {
        return Err(KernelError::InvalidRequest(
            "old_string must not be empty".to_owned(),
        ));
    }
    let path = resolve_path(cwd, &args.path)?;
    let bytes = fs::read(&path).map_err(|error| path_error("read", &path, error))?;
    let content = decode_text(bytes, &path)?;
    let occurrences = content.matches(&args.old_string).count();
    if occurrences == 0 {
        return Err(KernelError::InvalidRequest(format!(
            "old_string not found in `{}`",
            path.display()
        )));
    }
    if occurrences > 1 {
        return Err(KernelError::InvalidRequest(format!(
            "old_string occurs {occurrences} times in `{}`; include more context to make it unique",
            path.display()
        )));
    }
    let updated = content.replacen(&args.old_string, &args.new_string, 1);
    fs::write(&path, updated.as_bytes()).map_err(|error| path_error("write", &path, error))?;
    Ok(format!(
        "Edited {} successfully ({} bytes)",
        path.display(),
        updated.len()
    ))
}

fn decode_text(bytes: Vec<u8>, path: &Path) -> Result<String, KernelError> {
    String::from_utf8(bytes).map_err(|_| {
        KernelError::InvalidRequest(format!("file `{}` is not valid UTF-8", path.display()))
    })
}
