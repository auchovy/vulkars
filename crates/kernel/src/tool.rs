// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 工具定义、工具目录与本地执行器。

use std::future::Future;
use std::path::{Component, Path, PathBuf};
use std::pin::Pin;

use protocol::message::ToolCall;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::KernelError;

mod files;
mod search;
mod shell;

/// 提供给模型选用的工具定义。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ToolDefinition {
    pub name: String,
    pub description: String,
    /// JSON Schema 描述工具参数。
    pub parameters: Value,
}

/// 本回合暴露给模型的工具集合。
#[derive(Clone, Debug, Default)]
pub(crate) struct ToolCatalog {
    definitions: Vec<ToolDefinition>,
}

impl ToolCatalog {
    pub(crate) fn new(definitions: Vec<ToolDefinition>) -> Self {
        Self { definitions }
    }

    pub(crate) fn definitions(&self) -> &[ToolDefinition] {
        &self.definitions
    }

    pub(crate) fn contains(&self, name: &str) -> bool {
        self.definitions.iter().any(|tool| tool.name == name)
    }
}

pub(crate) type ToolFuture<'a> =
    Pin<Box<dyn Future<Output = Result<String, KernelError>> + Send + 'a>>;

/// 工具执行的外部调用边界；只能由 kernel 的回合执行器调用。
pub(crate) trait ToolExecutor: Send + Sync {
    fn execute<'a>(&'a self, call: &'a ToolCall) -> ToolFuture<'a>;

    /// 执行器的工作目录；回合 diff 采集需要用它把相对路径还原为宿主路径。
    fn workspace(&self) -> Option<&Path> {
        None
    }
}

/// 返回会修改文件的工具调用所指向的宿主路径；只读工具或参数非法时返回 `None`。
pub(crate) fn diff_path(cwd: &Path, call: &ToolCall) -> Option<PathBuf> {
    if !matches!(call.name.as_str(), "write" | "edit") {
        return None;
    }
    let path = call.arguments.get("path")?.as_str()?;
    resolve_path(cwd, path).ok()
}

/// 内置本地工具执行器：文件读写、搜索与 shell 命令。
pub(crate) struct LocalToolExecutor {
    cwd: PathBuf,
}

impl LocalToolExecutor {
    /// 以宿主目录 `cwd` 作为工具的工作目录。
    pub(crate) fn new(cwd: impl Into<PathBuf>) -> Self {
        Self { cwd: cwd.into() }
    }

    /// 内置工具定义列表；调用名与定义名一一对应。
    pub(crate) fn catalog() -> ToolCatalog {
        ToolCatalog::new(vec![
            files::read_definition(),
            files::write_definition(),
            files::edit_definition(),
            search::glob_definition(),
            search::grep_definition(),
            shell::definition(),
        ])
    }
}

impl ToolExecutor for LocalToolExecutor {
    fn execute<'a>(&'a self, call: &'a ToolCall) -> ToolFuture<'a> {
        let cwd = self.cwd.clone();
        Box::pin(async move {
            match call.name.as_str() {
                "read" => files::read(cwd, call.arguments.clone()).await,
                "write" => files::write(cwd, call.arguments.clone()).await,
                "edit" => files::edit(cwd, call.arguments.clone()).await,
                "glob" => search::glob(cwd, call.arguments.clone()).await,
                "grep" => search::grep(cwd, call.arguments.clone()).await,
                "shell" => shell::shell(cwd, call.arguments.clone()).await,
                _ => Err(KernelError::InvalidRequest(format!(
                    "unknown tool: {}",
                    call.name
                ))),
            }
        })
    }

    fn workspace(&self) -> Option<&Path> {
        Some(&self.cwd)
    }
}

/// 在阻塞线程池里执行同步工具逻辑，避免占用 tokio worker。
pub(super) async fn blocking<T>(
    work: impl FnOnce() -> Result<T, KernelError> + Send + 'static,
) -> Result<T, KernelError>
where
    T: Send + 'static,
{
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|error| KernelError::InvalidRequest(format!("tool task failed: {error}")))?
}

/// 解析模型传入的参数对象；缺失或类型错误统一转成 InvalidRequest。
pub(super) fn parse_args<T>(tool: &str, arguments: Value) -> Result<T, KernelError>
where
    T: DeserializeOwned,
{
    serde_json::from_value(arguments).map_err(|error| {
        KernelError::InvalidRequest(format!("invalid arguments for tool `{tool}`: {error}"))
    })
}

/// 把参数路径解析为工作目录内的宿主绝对路径；`..` 越出工作目录视为非法。
pub(super) fn resolve_path(cwd: &Path, input: &str) -> Result<PathBuf, KernelError> {
    if input.is_empty() || input.contains('\0') {
        return Err(invalid_path(input));
    }
    let path = Path::new(input);
    let joined = if path.is_absolute() {
        path.to_path_buf()
    } else {
        cwd.join(path)
    };
    let normalized = normalize_path(&joined).ok_or_else(|| invalid_path(input))?;
    if !normalized.starts_with(cwd) {
        return Err(invalid_path(input));
    }
    Ok(normalized)
}

fn invalid_path(input: &str) -> KernelError {
    KernelError::InvalidRequest(format!("invalid path `{input}`"))
}

/// 消解 `.` 与 `..`；`..` 越过根路径时返回 `None`。
fn normalize_path(path: &Path) -> Option<PathBuf> {
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Prefix(prefix) => normalized.push(prefix.as_os_str()),
            Component::RootDir => normalized.push(Path::new(std::path::MAIN_SEPARATOR_STR)),
            Component::CurDir => {}
            Component::ParentDir => {
                if !normalized.pop() {
                    return None;
                }
            }
            Component::Normal(part) => normalized.push(part),
        }
    }
    Some(normalized)
}

/// 给文件操作错误附上操作与路径，便于模型定位失败原因。
pub(super) fn path_error(action: &str, path: &Path, error: std::io::Error) -> KernelError {
    KernelError::InvalidRequest(format!(
        "failed to {action} `{}`: {error}",
        path.display()
    ))
}
