// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 可用 shell 发现（对应 TS `ShellSelect`）。

use std::path::Path;

use protocol::config::ShellOption;

const CANDIDATES: [&str; 6] = [
    "/bin/zsh",
    "/bin/bash",
    "/bin/sh",
    "/usr/bin/zsh",
    "/usr/bin/bash",
    "/usr/bin/fish",
];

/// 列出当前环境可用的 shell；`$SHELL` 排在首位，重复路径去掉。
pub(crate) fn list() -> Vec<ShellOption> {
    let mut paths: Vec<String> = Vec::new();
    if let Some(shell) = std::env::var("SHELL")
        .ok()
        .filter(|value| !value.trim().is_empty())
    {
        paths.push(shell);
    }
    paths.extend(CANDIDATES.iter().map(|path| (*path).to_owned()));

    let mut options = Vec::new();
    for path in paths {
        if options
            .iter()
            .any(|option: &ShellOption| option.path == path)
        {
            continue;
        }
        let file = Path::new(&path);
        if !file.is_file() {
            continue;
        }
        let name = file
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.clone());
        let acceptable = matches!(
            name.as_str(),
            "zsh" | "bash" | "sh" | "fish" | "dash" | "ksh"
        );
        options.push(ShellOption {
            path,
            name,
            acceptable,
        });
    }
    options
}
