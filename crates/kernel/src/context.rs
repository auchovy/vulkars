// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 会话上下文组装（对应 TS `SessionContext` / `SessionModelRequest` 的提示词部分）。
//!
//! 系统提示词按固定顺序拼接：基础提示词、会话代理的 system、会话级 prompt，
//! 以及配置 `instructions` 指向的本地文件。指令文件同步读取，远程 URL 暂不抓取。

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use protocol::config::ConfigInfo;
use protocol::message::{ContentPart, Message, Role};
use serde_json::Value;

use crate::session::Session;

/// 显式指定代理 system 的版本；`agent_system` 为空时按会话代理解析。
pub(crate) fn build_system_for_agent(
    base: &str,
    session: &Session,
    info: &ConfigInfo,
    workspace: Option<&Path>,
    agent_system: Option<&str>,
) -> String {
    let mut parts: Vec<String> = Vec::new();
    push_part(&mut parts, base);
    let agent_id = session.agent.as_deref().or(info.default_agent.as_deref());
    let system = agent_system
        .filter(|text| !text.trim().is_empty())
        .map(str::to_owned)
        .or_else(|| {
            agent_id
                .and_then(|id| crate::agent::get(info, None, id))
                .and_then(|agent| agent.system)
        });
    if let Some(system) = system {
        push_part(&mut parts, &system);
    }
    if let Some(prompt) = session.prompt.as_deref() {
        push_part(&mut parts, &session_block(prompt));
    }
    let instructions = instruction_files(info, workspace);
    if !instructions.is_empty() {
        parts.push(instructions.join("\n\n"));
    }
    parts.join("\n\n")
}

/// 发给模型的消息列表：压缩 checkpoint 及之后的会话时间线。
pub(crate) fn build_messages(session: &Session) -> Vec<Message> {
    session
        .context_messages()
        .into_iter()
        .map(|mut message| {
            replay_step_title(&mut message);
            message
        })
        .collect()
}

/// 历史回放时把 assistant 消息的 `metadata.stepTitle` 还原成 `<step>` 前缀，
/// 对应 TS `to-llm-message.ts` 的 assistant 分支。
fn replay_step_title(message: &mut Message) {
    if message.role != Role::Assistant {
        return;
    }
    let Some(title) = message
        .metadata
        .as_ref()
        .and_then(|metadata| metadata.get("stepTitle"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|title| !title.is_empty())
        .map(str::to_owned)
    else {
        return;
    };
    let Some(ContentPart::Text { text }) = message
        .parts
        .iter_mut()
        .find(|part| matches!(part, ContentPart::Text { .. }))
    else {
        return;
    };
    if !text.trim_start().starts_with("<step>") {
        *text = format!("<step>{title}</step>\n{text}");
    }
}

fn push_part(parts: &mut Vec<String>, text: &str) {
    if !text.trim().is_empty() {
        parts.push(text.to_owned());
    }
}

/// 与 TS `sessionBlock` 保持一致的会话级指令包装。
fn session_block(prompt: &str) -> String {
    [
        "# Session instructions",
        "",
        "The user wrote these instructions for this session only.",
        "They apply on top of the project's instructions for as long as this session runs.",
        "",
        prompt,
    ]
    .join("\n")
}

/// 读取配置 `instructions` 指向的本地文件，按出现顺序去重返回渲染文本。
fn instruction_files(info: &ConfigInfo, workspace: Option<&Path>) -> Vec<String> {
    let Some(patterns) = &info.instructions else {
        return Vec::new();
    };
    let mut seen = BTreeSet::new();
    let mut files = Vec::new();
    for pattern in patterns {
        for path in expand_pattern(pattern, workspace) {
            let resolved = fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
            if !seen.insert(resolved.clone()) {
                continue;
            }
            let Ok(content) = fs::read_to_string(&resolved) else {
                continue;
            };
            files.push(format!(
                "Instructions from: {}\n{}",
                resolved.to_string_lossy(),
                content
            ));
        }
    }
    files
}

/// 展开单个 `instructions` 条目；支持 `~/`、直接路径与 `*`/`**` 段通配。
fn expand_pattern(pattern: &str, workspace: Option<&Path>) -> Vec<PathBuf> {
    // 过渡简化：TS 会抓取远程指令；同步构建 system 时不做网络请求。
    if pattern.starts_with("http://") || pattern.starts_with("https://") {
        return Vec::new();
    }
    let expanded = match pattern.strip_prefix("~/") {
        Some(rest) => match std::env::var_os("HOME") {
            Some(home) => PathBuf::from(home)
                .join(rest)
                .to_string_lossy()
                .into_owned(),
            None => return Vec::new(),
        },
        None => pattern.to_owned(),
    };
    if !has_glob(&expanded) {
        let path = Path::new(&expanded);
        let resolved = if path.is_absolute() {
            path.to_path_buf()
        } else {
            let Some(base) = workspace else {
                return Vec::new();
            };
            base.join(path)
        };
        return resolved.is_file().then_some(resolved).into_iter().collect();
    }
    let normalized = expanded.replace('\\', "/");
    let base = if normalized.starts_with('/') {
        PathBuf::from("/")
    } else {
        match workspace {
            Some(base) => base.to_path_buf(),
            None => return Vec::new(),
        }
    };
    let segments: Vec<&str> = normalized
        .split('/')
        .filter(|segment| !segment.is_empty())
        .collect();
    let mut out = BTreeSet::new();
    expand_segments(&base, &segments, &mut out);
    out.into_iter().collect()
}

fn has_glob(value: &str) -> bool {
    value.contains('*') || value.contains('?') || value.contains('[')
}

fn expand_segments(dir: &Path, segments: &[&str], out: &mut BTreeSet<PathBuf>) {
    let Some((first, rest)) = segments.split_first() else {
        if dir.is_file() {
            out.insert(dir.to_path_buf());
        }
        return;
    };
    if *first == "**" {
        expand_segments(dir, rest, out);
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                expand_segments(&path, segments, out);
            }
        }
        return;
    }
    if first.contains('*') || first.contains('?') {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            if !segment_matches(first, &name.to_string_lossy()) {
                continue;
            }
            expand_segments(&entry.path(), rest, out);
        }
        return;
    }
    let next = dir.join(first);
    if next.exists() {
        expand_segments(&next, rest, out);
    }
}

/// 单个路径段的 `*`/`?` 通配匹配。
fn segment_matches(pattern: &str, name: &str) -> bool {
    let pattern: Vec<char> = pattern.chars().collect();
    let name: Vec<char> = name.chars().collect();
    let (mut p, mut n) = (0usize, 0usize);
    let (mut star, mut mark) = (None, 0usize);
    while n < name.len() {
        if p < pattern.len() && (pattern[p] == '?' || pattern[p] == name[n]) {
            p += 1;
            n += 1;
        } else if p < pattern.len() && pattern[p] == '*' {
            star = Some(p);
            p += 1;
            mark = n;
        } else if let Some(star_index) = star {
            p = star_index + 1;
            mark += 1;
            n = mark;
        } else {
            return false;
        }
    }
    while p < pattern.len() && pattern[p] == '*' {
        p += 1;
    }
    p == pattern.len()
}
