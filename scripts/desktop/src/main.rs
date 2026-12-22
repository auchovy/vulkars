// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! `cargo desktop` 外部子命令：按生产优化配置构建并运行桌面客户端。
//!
//! 客户端会复用同目录的 `vulkars-server` 并托管该子进程。

use std::env;
use std::error::Error;
use std::process::{Command, ExitCode};

const USAGE: &str = "用法: cargo desktop";

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(error) => {
            eprintln!("desktop: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<ExitCode, Box<dyn Error>> {
    let args: Vec<String> = env::args().skip(1).collect();
    // `cargo desktop` 调用外部子命令时会把子命令名本身作为第一个参数传入。
    let rest = match args.first().map(String::as_str) {
        Some("desktop") => &args[1..],
        _ => &args[..],
    };
    match rest.first().map(String::as_str) {
        None => desktop(),
        Some("-h" | "--help") => {
            println!("{USAGE}");
            Ok(ExitCode::SUCCESS)
        }
        Some(other) => Err(format!("未知参数 `{other}`\n{USAGE}").into()),
    }
}

/// 按生产优化 profile 构建服务端，再运行客户端；客户端会复用同目录的
/// `vulkars-server` 并托管它。
fn desktop() -> Result<ExitCode, Box<dyn Error>> {
    let status = cargo()
        .args([
            "build",
            "--profile",
            "desktop",
            "--package",
            "server",
            "--bin",
            "vulkars-server",
        ])
        .status()?;
    if !status.success() {
        return Err(format!("构建 vulkars-server 失败: {status}").into());
    }
    let status = cargo()
        .args([
            "run",
            "--profile",
            "desktop",
            "--package",
            "app",
            "--bin",
            "vulkars",
        ])
        .status()?;
    Ok(ExitCode::from(status.code().unwrap_or(1) as u8))
}

fn cargo() -> Command {
    Command::new(env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
}
