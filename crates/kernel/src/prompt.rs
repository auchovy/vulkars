// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 默认系统提示词（对应 `packages/core/src/session/runner/prompt/system.txt`）。

use crate::tool::ToolDefinition;

const TEMPLATE: &str = include_str!("prompt/system.txt");
const TOOL_GUIDANCE: &str = "${VULKARA_TOOL_GUIDANCE}";

/// 内核默认系统提示词模板，保留工具指导占位。
pub(crate) fn default_prompt() -> &'static str {
    TEMPLATE
}

/// 按当前可用工具渲染系统提示词；自定义提示词不含占位时原样返回。
pub(crate) fn render(prompt: &str, tools: &[ToolDefinition]) -> String {
    if !prompt.contains(TOOL_GUIDANCE) {
        return prompt.to_owned();
    }
    let mut instructions = Vec::new();
    if tools.iter().any(|tool| tool.name == "shell") {
        instructions.push(
            "- Prefer the dedicated tools over shell commands; fall back to shell only when a tool cannot do what is needed.",
        );
    }
    if tools.iter().any(|tool| tool.name == "write") {
        instructions.push(
            "- Use the write tool to create a file or replace its contents entirely. Prefer the edit tool for partial changes.",
        );
    }
    if tools.iter().any(|tool| tool.name == "edit") {
        instructions.push(
            "- Use the edit tool for partial changes to existing text files. It replaces the exact text in `oldString` with `newString`, and the two values must differ. By default, `oldString` must match exactly once. If there are multiple matches, add more surrounding context to make it unique, or set `replaceAll` to true to replace every occurrence.",
        );
    }
    prompt.replace(TOOL_GUIDANCE, &instructions.join("\n"))
}
