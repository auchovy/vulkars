// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 工具调用的分类、描述与状态判断。
//!
//! 规则对应 `packages/session-ui/src/answer/tool.ts` 与
//! `packages/session-ui/src/message/current-tool-state.ts`，同时服务两套时间线投影。

use regex::Regex;
use serde_json::{Map, Value, json};
use std::sync::LazyLock;

use crate::message::{ExecuteCallStatus, ExecuteToolCall, SessionError, ToolPart, ToolState};
use crate::types::ProcessActivity;

/// 代码模式脚本中独立成行的记忆保存调用名。
pub const MEMORY_SAVE_CALL: &str = "memory.save";

static IMAGE_PATH: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\.(png|jpe?g|gif|webp)$").unwrap());

/// 工具输入视图：流式阶段是原始文本，解析后是对象。
pub enum ToolInput<'a> {
    Text(&'a str),
    Object(&'a Map<String, Value>),
}

/// 工具结果的图片附件。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolImage {
    pub uri: String,
    pub mime: String,
    pub name: Option<String>,
}

impl ToolState {
    /// 返回工具输入的统一视图。
    pub fn input_view(&self) -> ToolInput<'_> {
        match self {
            Self::Streaming { input } => ToolInput::Text(input),
            Self::Running { input, .. }
            | Self::Completed { input, .. }
            | Self::Error { input, .. } => ToolInput::Object(input),
        }
    }

    /// 错误状态携带的错误。
    pub fn error(&self) -> Option<&SessionError> {
        match self {
            Self::Error { error, .. } => Some(error),
            _ => None,
        }
    }
}

/// 去掉工具名的 `vulkara_` 命名空间前缀。
pub fn tool_label(name: &str) -> String {
    name.strip_prefix("vulkara_").unwrap_or(name).to_string()
}

/// 工具声明的图标标记；旧记录缺少 `icon` 时按名称约定推导。
pub fn tool_mark(tool: &ToolPart) -> String {
    if let Some(icon) = tool.icon.as_ref().filter(|icon| !icon.is_empty()) {
        return icon.clone();
    }
    let label = tool_label(&tool.name);
    let alias = match label.as_str() {
        "execute" | "bash" => "shell",
        _ => label.as_str(),
    };
    let sanitized: String = alias
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    format!("tool-{sanitized}")
}

/// 读取工具输入中的文本字段，优先返回第一个非空值。
fn input_field(input: &Map<String, Value>, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|key| {
        let value = input.get(*key)?;
        let text = value.as_str()?;
        let trimmed = text.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    })
}

/// 汇总工具摘要时优先读取的参数键。
fn input_keys(name: &str) -> &'static [&'static str] {
    match name {
        "edit" | "write" | "patch" | "apply_patch" | "read" => &["filePath", "path"],
        "shell" | "bash" | "execute" => &["command", "code"],
        "grep" | "glob" => &["pattern"],
        "websearch" => &["query"],
        "webfetch" => &["url"],
        _ => &["filePath", "path", "command", "query", "url", "description"],
    }
}

/// 折叠行展示的一行调用说明。
pub fn tool_summary(tool: &ToolPart) -> String {
    match tool.state.input_view() {
        ToolInput::Text(input) => {
            let trimmed = input.trim();
            if trimmed.is_empty() {
                tool.name.clone()
            } else {
                trimmed.to_string()
            }
        }
        ToolInput::Object(input) => {
            if let Some(detail) = input_field(input, input_keys(&tool.name)) {
                format!("{} {detail}", tool.name)
            } else {
                tool.name.clone()
            }
        }
    }
}

/// 工具结果中的图片附件，按返回顺序排列。
pub fn tool_images(tool: &ToolPart) -> Vec<ToolImage> {
    tool.state
        .content()
        .unwrap_or(&[])
        .iter()
        .filter_map(|part| {
            if part.get("type")?.as_str()? != "file" {
                return None;
            }
            let mime = part.get("mime")?.as_str()?;
            if !mime.starts_with("image/") {
                return None;
            }
            let uri = part.get("uri")?.as_str()?.to_string();
            let name = part
                .get("name")
                .and_then(Value::as_str)
                .map(ToString::to_string);
            Some(ToolImage {
                uri,
                mime: mime.to_string(),
                name,
            })
        })
        .collect()
}

/// 读操作当前是否展示图片结果。
fn reads_image(tool: &ToolPart) -> bool {
    if !tool_images(tool).is_empty() {
        return true;
    }
    let ToolInput::Object(input) = tool.state.input_view() else {
        return false;
    };
    let path = match input.get("path") {
        Some(Value::Null) | None => input.get("filePath"),
        Some(value) => Some(value),
    };
    path.and_then(Value::as_str)
        .is_some_and(|path| IMAGE_PATH.is_match(path))
}

/// 工具所属的工作类别。
pub fn tool_activity(tool: &ToolPart) -> ProcessActivity {
    let name = tool.name.as_str();
    if name == "read_image" {
        return ProcessActivity::ReadImage;
    }
    if name == "read" {
        return if reads_image(tool) {
            ProcessActivity::ReadImage
        } else {
            ProcessActivity::Read
        };
    }
    if name == "grep" || name == "glob" || name == "list" || name.ends_with("_inspect") {
        return ProcessActivity::Search;
    }
    if ["edit", "write", "patch", "apply_patch"].contains(&name) {
        return ProcessActivity::Edit;
    }
    if ["shell", "bash", "execute"].contains(&name) {
        return ProcessActivity::Commands;
    }
    if name == "webfetch" {
        return ProcessActivity::WebFetch;
    }
    if name == "websearch" {
        return ProcessActivity::WebSearch;
    }
    if name == "subagent" || name == "task" {
        return ProcessActivity::Subagents;
    }
    if ["todo", "todowrite", "task_plan"].contains(&name) {
        return ProcessActivity::Plan;
    }
    if name.starts_with("memory_") {
        return ProcessActivity::Memory;
    }
    ProcessActivity::Tools
}

/// 行旁边展示的参数文本，优先使用作者写下的描述。
pub fn tool_description(tool: &ToolPart) -> Option<String> {
    match tool.state.input_view() {
        ToolInput::Text(input) => {
            let trimmed = input.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            }
        }
        ToolInput::Object(input) => {
            let keys: &[&str] = if tool.name == "skill" {
                &["name", "skill"]
            } else {
                &[
                    "description",
                    "command",
                    "cmd",
                    "filePath",
                    "path",
                    "pattern",
                    "url",
                    "query",
                    "task",
                ]
            };
            input_field(input, keys)
        }
    }
}

/// 工具结果的文本输出；运行中读取 metadata 的 `output`。
pub fn tool_output(tool: &ToolPart) -> Option<String> {
    if let ToolState::Running { metadata, .. } = &tool.state {
        return metadata
            .get("output")
            .and_then(Value::as_str)
            .map(ToString::to_string);
    }
    let content = tool.state.content()?;
    let text = content
        .iter()
        .filter_map(|item| {
            if item.get("type").and_then(Value::as_str) == Some("text") {
                item.get("text").and_then(Value::as_str)
            } else {
                None
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    if text.is_empty() { None } else { Some(text) }
}

/// 工具自身的错误消息。
pub fn tool_error(tool: &ToolPart) -> Option<String> {
    tool.state.error().map(|error| error.message.clone())
}

/// 展开视图展示的内容：输入正文加错误或输出。
pub fn tool_detail(tool: &ToolPart) -> String {
    let body = match tool.state.input_view() {
        ToolInput::Text(input) => input.to_string(),
        ToolInput::Object(input) => {
            serde_json::to_string_pretty(&Value::Object(input.clone())).unwrap_or_default()
        }
    };
    let tail = tool_error(tool).or_else(|| tool_output(tool));
    let mut parts: Vec<String> = Vec::new();
    if !body.is_empty() {
        parts.push(body);
    }
    if let Some(tail) = tail.filter(|value| !value.is_empty()) {
        parts.push(tail);
    }
    parts.join("\n\n")
}

/// 当前状态的工具元数据，缺省视为空对象。
pub fn current_tool_metadata(tool: &ToolPart) -> Option<&Map<String, Value>> {
    tool.state.metadata()
}

/// 壳体命令结果是否失败；完成状态把进程结局写在 metadata 里。
pub fn shell_result_failed(metadata: Option<&Map<String, Value>>) -> bool {
    let Some(metadata) = metadata else {
        return false;
    };
    let timed_out = metadata.get("timeout") == Some(&Value::Bool(true));
    let failed_exit = metadata
        .get("exit")
        .and_then(Value::as_f64)
        .is_some_and(|exit| exit != 0.0);
    timed_out || failed_exit
}

/// 一次代码模式嵌套调用是否成功解析。
fn parse_execute_call(value: &Value) -> Option<ExecuteToolCall> {
    let object = value.as_object()?;
    let tool = object.get("tool")?.as_str()?.to_string();
    let status = match object.get("status")?.as_str()? {
        "running" => ExecuteCallStatus::Running,
        "completed" => ExecuteCallStatus::Completed,
        "error" => ExecuteCallStatus::Error,
        _ => return None,
    };
    let input = match object.get("input") {
        None => None,
        Some(Value::Object(input)) => Some(input.clone()),
        Some(_) => return None,
    };
    let output = object.get("output").cloned();
    Some(ExecuteToolCall {
        tool,
        status,
        input,
        output,
    })
}

/// 读取代码模式脚本上报的嵌套调用；格式不对的条目会被丢弃。
pub fn execute_tool_calls(metadata: Option<&Map<String, Value>>) -> Vec<ExecuteToolCall> {
    let Some(Value::Array(calls)) = metadata.and_then(|metadata| metadata.get("toolCalls")) else {
        return Vec::new();
    };
    calls.iter().filter_map(parse_execute_call).collect()
}

/// 代码模式结果中是否存在失败的嵌套调用。
fn execute_tool_failed(metadata: Option<&Map<String, Value>>) -> bool {
    let errored = metadata
        .and_then(|metadata| metadata.get("error"))
        .is_some_and(|value| value == &Value::Bool(true));
    errored
        || execute_tool_calls(metadata)
            .iter()
            .any(|call| call.status == ExecuteCallStatus::Error)
}

/// 当前工具是否处于失败态，包括完成结果中携带的失败。
pub fn current_tool_failed(tool: &ToolPart) -> bool {
    if tool.state.status() == "error" {
        return true;
    }
    let metadata = current_tool_metadata(tool);
    if tool.name == "execute" && execute_tool_failed(metadata) {
        return true;
    }
    tool.name == "shell" && tool.state.status() == "completed" && shell_result_failed(metadata)
}

/// 把代码模式脚本中的 `memory.save` 调用投影成独立的记忆工具行。
pub fn memory_call_part(source: &ToolPart, call: &ExecuteToolCall, index: usize) -> ToolPart {
    let id = format!("{}:memory:{index}", source.id);
    let input = call.input.clone().unwrap_or_default();
    let time = source.time.clone();
    let state = match call.status {
        ExecuteCallStatus::Error => ToolState::Error {
            input,
            error: SessionError {
                kind: MEMORY_SAVE_CALL.to_string(),
                message: "保存记忆失败。".to_string(),
                status: None,
                response: None,
                retry_after_ms: None,
            },
            content: None,
            metadata: None,
        },
        ExecuteCallStatus::Running => ToolState::Running {
            input,
            metadata: Map::new(),
        },
        ExecuteCallStatus::Completed => {
            let content = vec![json!({ "type": "text", "text": "" })];
            let metadata = call.output.as_ref().map(|output| {
                let mut metadata = Map::new();
                metadata.insert("output".to_string(), output.clone());
                metadata
            });
            ToolState::Completed {
                input,
                content,
                metadata,
            }
        }
    };
    ToolPart {
        id,
        name: "memory_save".to_string(),
        icon: None,
        executed: None,
        native: None,
        state,
        time,
        version: source.version,
    }
}
