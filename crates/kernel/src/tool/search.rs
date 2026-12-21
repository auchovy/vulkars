// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 搜索工具：glob、grep，以及共用的文件遍历与通配符匹配。

use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::{Value, json};

use crate::error::KernelError;
use crate::tool::{ToolDefinition, blocking, parse_args, path_error, resolve_path};

const MAX_GLOB_RESULTS: usize = 200;
const MAX_GREP_RESULTS: usize = 200;
const MAX_GREP_FILE_BYTES: u64 = 2 * 1024 * 1024;
const MAX_GREP_LINE_CHARS: usize = 2000;

#[derive(Deserialize)]
struct GlobArgs {
    pattern: String,
    path: Option<String>,
}

#[derive(Deserialize)]
struct GrepArgs {
    pattern: String,
    path: Option<String>,
    glob: Option<String>,
}

pub(super) fn glob_definition() -> ToolDefinition {
    ToolDefinition {
        name: "glob".to_owned(),
        description: "Find files matching a glob pattern. Returns sorted paths relative to the working directory, capped at 200 results; skips .git and target directories.".to_owned(),
        parameters: json!({
            "type": "object",
            "properties": {
                "pattern": {
                    "type": "string",
                    "description": "Glob pattern relative to path (supports *, ** and ?)."
                },
                "path": {
                    "type": "string",
                    "description": "Base directory to search (defaults to the working directory)."
                }
            },
            "required": ["pattern"]
        }),
    }
}

pub(super) fn grep_definition() -> ToolDefinition {
    ToolDefinition {
        name: "grep".to_owned(),
        description: "Search file contents for literal text. Returns `path:line:content` with paths relative to the working directory, capped at 200 results; skips binary files, files larger than 2 MB, .git and target directories.".to_owned(),
        parameters: json!({
            "type": "object",
            "properties": {
                "pattern": {
                    "type": "string",
                    "description": "Literal text to search for."
                },
                "path": {
                    "type": "string",
                    "description": "File or directory to search (defaults to the working directory)."
                },
                "glob": {
                    "type": "string",
                    "description": "Optional glob pattern to filter file paths (supports *, ** and ?)."
                }
            },
            "required": ["pattern"]
        }),
    }
}

pub(super) async fn glob(cwd: PathBuf, arguments: Value) -> Result<String, KernelError> {
    let args: GlobArgs = parse_args("glob", arguments)?;
    blocking(move || glob_files(&cwd, &args)).await
}

pub(super) async fn grep(cwd: PathBuf, arguments: Value) -> Result<String, KernelError> {
    let args: GrepArgs = parse_args("grep", arguments)?;
    blocking(move || grep_files(&cwd, &args)).await
}

fn glob_files(cwd: &Path, args: &GlobArgs) -> Result<String, KernelError> {
    let base = resolve_path(cwd, args.path.as_deref().unwrap_or("."))?;
    let metadata = fs::metadata(&base).map_err(|error| path_error("inspect", &base, error))?;
    if !metadata.is_dir() {
        return Err(KernelError::InvalidRequest(format!(
            "`{}` is not a directory",
            base.display()
        )));
    }
    let mut matched: Vec<String> = collect_files(&base)
        .into_iter()
        .filter_map(|path| {
            let relative = relative_path(&path, &base);
            matches_pattern(&args.pattern, &relative).then(|| relative_path(&path, cwd))
        })
        .collect();
    matched.sort();
    if matched.is_empty() {
        return Ok("no files found".to_owned());
    }
    let total = matched.len();
    matched.truncate(MAX_GLOB_RESULTS);
    let mut output = matched.join("\n");
    if total > MAX_GLOB_RESULTS {
        output.push_str(&format!(
            "\n... (truncated: showing {MAX_GLOB_RESULTS} of {total} matches)"
        ));
    }
    Ok(output)
}

fn grep_files(cwd: &Path, args: &GrepArgs) -> Result<String, KernelError> {
    if args.pattern.is_empty() {
        return Err(KernelError::InvalidRequest(
            "pattern must not be empty".to_owned(),
        ));
    }
    let target = resolve_path(cwd, args.path.as_deref().unwrap_or("."))?;
    let files = search_files(&target, args.glob.as_deref())?;
    let mut results = Vec::new();
    let mut truncated = false;
    'files: for file in files {
        let Ok(metadata) = fs::metadata(&file) else {
            continue;
        };
        if metadata.len() > MAX_GREP_FILE_BYTES {
            continue;
        }
        // 非 UTF-8 文件通常被视为二进制内容，直接跳过。
        let Ok(bytes) = fs::read(&file) else {
            continue;
        };
        let Ok(content) = String::from_utf8(bytes) else {
            continue;
        };
        for (index, line) in content.lines().enumerate() {
            if !line.contains(&args.pattern) {
                continue;
            }
            if results.len() == MAX_GREP_RESULTS {
                truncated = true;
                break 'files;
            }
            results.push(format!(
                "{}:{}:{}",
                relative_path(&file, cwd),
                index + 1,
                clamp_line(line)
            ));
        }
    }
    if results.is_empty() {
        return Ok("no matches found".to_owned());
    }
    let mut output = results.join("\n");
    if truncated {
        output.push_str(&format!("\n... (truncated at {MAX_GREP_RESULTS} matches)"));
    }
    Ok(output)
}

fn search_files(target: &Path, glob: Option<&str>) -> Result<Vec<PathBuf>, KernelError> {
    let metadata = fs::metadata(target).map_err(|error| path_error("inspect", target, error))?;
    if metadata.is_file() {
        let relative = target
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default();
        if !glob.is_none_or(|pattern| matches_pattern(pattern, relative)) {
            return Ok(Vec::new());
        }
        return Ok(vec![target.to_path_buf()]);
    }
    let mut matched: Vec<PathBuf> = collect_files(target)
        .into_iter()
        .filter(|path| {
            let relative = relative_path(path, target);
            glob.is_none_or(|pattern| matches_pattern(pattern, &relative))
        })
        .collect();
    matched.sort();
    Ok(matched)
}

/// 递归收集普通文件的完整宿主路径。
/// 跳过 `.git`、`target` 目录，避免进入巨型目录；不可读目录直接跳过。
fn collect_files(base: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut directories = vec![base.to_path_buf()];
    while let Some(directory) = directories.pop() {
        let Ok(entries) = fs::read_dir(&directory) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            // 符号链接与 junction 不进入遍历，避免越界或循环。
            if file_type.is_symlink() {
                continue;
            }
            let path = entry.path();
            if file_type.is_dir() {
                let skip = matches!(
                    path.file_name().and_then(|name| name.to_str()),
                    Some(".git") | Some("target")
                );
                if !skip {
                    directories.push(path);
                }
            } else if file_type.is_file() {
                files.push(path);
            }
        }
    }
    files
}

fn relative_path(path: &Path, base: &Path) -> String {
    let relative = path.strip_prefix(base).unwrap_or(path);
    relative.to_string_lossy().replace('\\', "/")
}

fn clamp_line(line: &str) -> String {
    if line.chars().count() <= MAX_GREP_LINE_CHARS {
        return line.to_owned();
    }
    let mut clamped: String = line.chars().take(MAX_GREP_LINE_CHARS).collect();
    clamped.push_str("... (line truncated)");
    clamped
}

/// 按目录段匹配 glob 模式：`*`/`?` 不跨目录，`**` 匹配零个或多个目录段。
fn matches_pattern(pattern: &str, path: &str) -> bool {
    let normalized = pattern.replace('\\', "/");
    let pattern_parts: Vec<&str> = normalized
        .trim_start_matches("./")
        .split('/')
        .filter(|part| !part.is_empty() && *part != ".")
        .collect();
    let path_parts: Vec<&str> = path
        .split('/')
        .filter(|part| !part.is_empty() && *part != ".")
        .collect();
    match_parts(&pattern_parts, &path_parts)
}

fn match_parts(pattern: &[&str], path: &[&str]) -> bool {
    let mut current = vec![false; path.len() + 1];
    current[0] = true;
    for part in pattern {
        let mut next = vec![false; path.len() + 1];
        if *part == "**" {
            next[0] = current[0];
            for index in 1..=path.len() {
                next[index] = current[index] || next[index - 1];
            }
        } else {
            for index in 1..=path.len() {
                next[index] = current[index - 1] && match_segment(part, path[index - 1]);
            }
        }
        current = next;
    }
    current[path.len()]
}

/// 单个路径段的通配匹配：`*` 匹配任意字符序列，`?` 匹配单个字符。
fn match_segment(pattern: &str, text: &str) -> bool {
    let pattern: Vec<char> = pattern.chars().collect();
    let text: Vec<char> = text.chars().collect();
    let (mut pi, mut ti) = (0, 0);
    let mut star: Option<usize> = None;
    let mut star_text = 0;
    while ti < text.len() {
        if pi < pattern.len() && (pattern[pi] == '?' || pattern[pi] == text[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < pattern.len() && pattern[pi] == '*' {
            star = Some(pi);
            star_text = ti;
            pi += 1;
        } else if let Some(star_index) = star {
            pi = star_index + 1;
            star_text += 1;
            ti = star_text;
        } else {
            return false;
        }
    }
    while pi < pattern.len() && pattern[pi] == '*' {
        pi += 1;
    }
    pi == pattern.len()
}
