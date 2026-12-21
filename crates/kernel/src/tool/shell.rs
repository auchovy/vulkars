// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! shell 工具：同步执行命令，带超时与输出大小限制。

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::{Value, json};

use crate::error::KernelError;
use crate::tool::{ToolDefinition, blocking, parse_args};

const DEFAULT_TIMEOUT_MS: u64 = 30_000;
const MAX_TIMEOUT_MS: u64 = 300_000;
const MAX_OUTPUT_BYTES: usize = 64 * 1024;
const POLL_INTERVAL: Duration = Duration::from_millis(10);

#[derive(Deserialize)]
struct ShellArgs {
    command: String,
    timeout_ms: Option<u64>,
}

pub(super) fn definition() -> ToolDefinition {
    ToolDefinition {
        name: "shell".to_owned(),
        description: "Execute a shell command and return combined stdout and stderr output (truncated to 64 KB). Commands time out after 30 seconds by default.".to_owned(),
        parameters: json!({
            "type": "object",
            "properties": {
                "command": {
                    "type": "string",
                    "description": "Shell command to execute."
                },
                "timeout_ms": {
                    "type": "integer",
                    "minimum": 1,
                    "maximum": MAX_TIMEOUT_MS,
                    "description": "Timeout in milliseconds (default 30000, max 300000)."
                }
            },
            "required": ["command"]
        }),
    }
}

pub(super) async fn shell(cwd: PathBuf, arguments: Value) -> Result<String, KernelError> {
    let args: ShellArgs = parse_args("shell", arguments)?;
    if args.command.trim().is_empty() {
        return Err(KernelError::InvalidRequest(
            "command must not be empty".to_owned(),
        ));
    }
    blocking(move || run_shell(&cwd, &args)).await
}

fn run_shell(cwd: &Path, args: &ShellArgs) -> Result<String, KernelError> {
    let timeout_ms = args
        .timeout_ms
        .unwrap_or(DEFAULT_TIMEOUT_MS)
        .clamp(1, MAX_TIMEOUT_MS);
    let mut command = shell_command(&args.command);
    command
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command.spawn().map_err(|error| {
        KernelError::InvalidRequest(format!("failed to start shell command: {error}"))
    })?;
    // 先启动读线程再等退出，避免输出撑满管道导致子进程阻塞。
    let stdout = child.stdout.take().map(spawn_reader);
    let stderr = child.stderr.take().map(spawn_reader);
    wait_for_exit(&mut child, timeout_ms)?;
    let stdout = stdout.map(join_reader).unwrap_or_default();
    let stderr = stderr.map(join_reader).unwrap_or_default();
    let mut output = String::from_utf8_lossy(&stdout).into_owned();
    let stderr = String::from_utf8_lossy(&stderr);
    if !stderr.is_empty() {
        if !output.is_empty() && !output.ends_with('\n') {
            output.push('\n');
        }
        output.push_str(&stderr);
    }
    Ok(truncate_output(output))
}

fn shell_command(command: &str) -> Command {
    #[cfg(windows)]
    {
        let mut shell = Command::new("cmd");
        shell.arg("/C").arg(command);
        shell
    }
    #[cfg(not(windows))]
    {
        let mut shell = Command::new("sh");
        shell.arg("-c").arg(command);
        shell
    }
}

fn spawn_reader(mut stream: impl Read + Send + 'static) -> JoinHandle<Vec<u8>> {
    thread::spawn(move || {
        let mut buffer = Vec::new();
        let _ = stream.read_to_end(&mut buffer);
        buffer
    })
}

fn join_reader(handle: JoinHandle<Vec<u8>>) -> Vec<u8> {
    handle.join().unwrap_or_default()
}

/// 轮询子进程状态直到退出；超时则终止进程并返回错误。
fn wait_for_exit(child: &mut Child, timeout_ms: u64) -> Result<(), KernelError> {
    let deadline = Instant::now() + Duration::from_millis(timeout_ms);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => return Ok(()),
            Ok(None) => {
                let now = Instant::now();
                if now >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(KernelError::InvalidRequest(format!(
                        "command timed out after {timeout_ms} ms"
                    )));
                }
                thread::sleep((deadline - now).min(POLL_INTERVAL));
            }
            Err(error) => {
                return Err(KernelError::InvalidRequest(format!(
                    "failed to wait for shell command: {error}"
                )));
            }
        }
    }
}

fn truncate_output(mut output: String) -> String {
    if output.len() <= MAX_OUTPUT_BYTES {
        return output;
    }
    let mut end = MAX_OUTPUT_BYTES;
    while end > 0 && !output.is_char_boundary(end) {
        end -= 1;
    }
    output.truncate(end);
    output.push_str("\n... (output truncated)");
    output
}
