// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 回答页的中文文案、工具标签与轮次步骤摘要。
//!
//! 对应 `packages/session-ui/src/answer/page.tsx` 的标签函数与
//! `packages/ui/src/i18n/zh.ts` 中 `ui.answer.*` 的文案。

use timeline::message::ToolPart;
use timeline::tool::{tool_activity, tool_description};
use timeline::types::{NodePayload, ProcessActivity, TimelineGroup, TimelineNode, TurnStatus};

/// 折叠块的轮次状态，对应 `foldState`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FoldState {
    Working,
    Worked,
    Stopped,
    Failed,
}

pub fn fold_state(status: TurnStatus) -> FoldState {
    match status {
        TurnStatus::Stopped => FoldState::Stopped,
        TurnStatus::Failed => FoldState::Failed,
        TurnStatus::Open => FoldState::Working,
        TurnStatus::Closed => FoldState::Worked,
    }
}

pub const WORKED: &str = "已完成";
pub const WORKING: &str = "工作中";
pub const WORKED_PREFIX: &str = "已完成，用时";
pub const WORKING_PREFIX: &str = "工作中，用时";
pub const THINKING: &str = "思考";
pub const STOPPED: &str = "已停止";
pub const FAILED: &str = "失败";
pub const ERROR_TITLE: &str = "回复失败";
pub const RETRY_VIEW: &str = "查看";
pub const RETRY_ERROR_DETAILS: &str = "错误详情";
pub const INSPECT: &str = "查看";
pub const INSPECT_CLOSE: &str = "关闭";
pub const COPY: &str = "复制";
pub const QUOTE: &str = "引用";
pub const COPIED: &str = "已复制";
pub const SEPARATOR: &str = " · ";
pub const DEEP_DIVING_ELLIPSIS: &str = "···";
pub const STEP_COMMA: &str = "、";
pub const STEP_SHARED_PREFIX: &str = "已";
pub const STEP_FIRST_REQUEST_LIVE: &str = "正在分析用户请求";
pub const STEP_FIRST_REQUEST_DONE: &str = "已理解用户请求";
pub const CONTEXT_INJECT: &str = "上下文注入";
pub const CONTEXT_CHANGE: &str = "上下文变化";
pub const IO_INPUT: &str = "输入";
pub const IO_OUTPUT: &str = "输出";
pub const READ_MORE: &str = "展开全文";
pub const SHOW_LESS: &str = "收起";
pub const ATTACHMENT_ALT: &str = "附件";
pub const IMAGE_KIND: &str = "图片";
pub const IMAGE_UNAVAILABLE: &str = "图片不可预览";
pub const DIAGNOSTIC_ERROR: &str = "失败";
pub const SYSTEM_REMINDER: &str = "系统提醒";
pub const INSTRUCTIONS_UPDATED: &str = "指令已更新";
pub const BACKGROUND: &str = "任务转后台通知";
pub const MEMORY_LOADED: &str = "已加载记忆";
pub const MEMORY_REMOVED: &str = "已移除记忆";
pub const MEMORY_PROJECT: &str = "已加载项目记忆";
pub const MEMORY_GLOBAL: &str = "已加载全局记忆";
pub const MEMORY_BOTH: &str = "已加载项目和全局记忆";
pub const MEMORY_SCOPE_PROJECT: &str = "项目记忆";
pub const MEMORY_SCOPE_GLOBAL: &str = "全局记忆";
pub const MEMORY_TRIGGER: &str = "触发词";
pub const MEMORY_EMPTY: &str = "没有记忆";
pub const WAKE_SHELL: &str = "脚本执行完成通知";
pub const WAKE_SHELL_FAILED: &str = "脚本执行失败通知";
pub const WAKE_SHELL_CANCELLED: &str = "脚本执行取消通知";
pub const WAKE_SUBAGENT: &str = "子代理完成通知";
pub const WAKE_SUBAGENT_FAILED: &str = "子代理失败通知";
pub const WAKE_SUBAGENT_CANCELLED: &str = "子代理取消通知";
pub const USAGE_LABEL: &str = "用量";
pub const FORK_RESPONSE: &str = "从此回答开发分支";
pub const CONTEXT_FALLBACK_ICON: &str = "file-document";

/// 活动类别未归类时按工具名取用的中文短名词。
fn tool_name(name: &str) -> Option<&'static str> {
    Some(match name {
        "create" => "会话创建",
        "send" => "发送",
        "sendinbox" => "排队发送",
        "fork" => "派生",
        "recall" => "撤回",
        "sessions" => "会话列表",
        "transcript" => "消息记录",
        "schedule_create" => "定时任务创建",
        "schedule_list" => "定时任务列表",
        "schedule_pause" => "定时任务暂停",
        "schedule_resume" => "定时任务恢复",
        "schedule_delete" => "定时任务删除",
        "worktree_create" => "工作区创建",
        "worktree_list" => "工作区列表",
        "worktree_remove" => "工作区移除",
        "session_move" => "会话移动",
        "session_rename" => "会话重命名",
        "models" => "模型列表",
        "knowledge_search" => "知识库检索",
        "list_mcp_resources" => "MCP 资源列表",
        "read_mcp_resource" => "MCP 资源读取",
        "experimental_image_generate" => "图片生成",
        "todowrite" => "任务清单",
        "question" => "提问",
        "skill" => "技能",
        "subagent" => "子代理",
        _ => return None,
    })
}

/// 工具动作类别，对应 `actionKey`。
pub fn action_key(name: &str) -> &'static str {
    match name {
        "shell" | "bash" | "execute" => "runCommand",
        "read" => "read",
        "grep" | "glob" => "search",
        "list" | "ls" => "list",
        "edit" | "write" | "patch" | "apply_patch" => "edit",
        "webfetch" => "browse",
        "websearch" => "webSearch",
        "subagent" | "task" => "subagent",
        "skill" => "skill",
        _ => "call",
    }
}

/// 工具动作类别的中文短语，对应 `TOOL_ACTIONS`。
pub fn action_label(key: &str) -> &'static str {
    match key {
        "runCommand" => "运行命令",
        "read" => "读取",
        "identifyImage" => "识别图片",
        "search" => "搜索",
        "list" => "列出文件",
        "edit" => "编辑",
        "write" => "写入",
        "browse" => "访问网页",
        "webSearch" => "搜索网页",
        "subagent" => "运行子代理",
        "skill" => "加载技能",
        _ => "调用工具",
    }
}

fn tool_title_table(label: &str) -> Option<(&'static str, &'static str)> {
    Some(match label {
        "create" => ("正在创建会话", "已创建会话"),
        "send" => ("正在发送消息", "已发送消息"),
        "sendinbox" => ("正在加入队列", "已加入队列"),
        "fork" => ("正在派生会话", "已派生会话"),
        "recall" => ("正在撤回消息", "已撤回消息"),
        "sessions" => ("正在列出会话", "已列出会话"),
        "transcript" => ("正在读取会话消息", "已读取会话消息"),
        "schedule_create" => ("正在创建定时任务", "已创建定时任务"),
        "schedule_list" => ("正在列出定时任务", "已列出定时任务"),
        "schedule_pause" => ("正在暂停定时任务", "已暂停定时任务"),
        "schedule_resume" => ("正在恢复定时任务", "已恢复定时任务"),
        "schedule_delete" => ("正在删除定时任务", "已删除定时任务"),
        "worktree_create" => ("正在创建工作区", "已创建工作区"),
        "worktree_list" => ("正在列出工作区", "已列出工作区"),
        "worktree_remove" => ("正在移除工作区", "已移除工作区"),
        "session_move" => ("正在移动会话", "已移动会话"),
        "session_rename" => ("正在重命名会话", "已重命名会话"),
        "models" => ("正在查找模型", "已查找模型"),
        "knowledge_search" => ("正在检索知识库", "已检索知识库"),
        "memory_save" => ("正在保存记忆", "已保存到记忆"),
        "memory_list" => ("正在读取记忆", "已读取记忆"),
        "memory_search" => ("正在检索记忆", "已检索记忆"),
        "memory_update" => ("正在更新记忆", "已更新记忆"),
        "memory_forget" => ("正在删除记忆", "已删除记忆"),
        "list_mcp_resources" => ("正在列出 MCP 资源", "已列出 MCP 资源"),
        "read_mcp_resource" => ("正在读取 MCP 资源", "已读取 MCP 资源"),
        "experimental_image_generate" => ("正在生成图片", "已生成图片"),
        "subagent" => ("正在运行子代理", "已运行子代理"),
        "skill" => ("正在加载技能", "已加载技能"),
        "question" => ("正在询问用户", "已询问用户"),
        "todowrite" => ("正在更新任务清单", "已更新任务清单"),
        _ => return None,
    })
}

/// 工具自己的一句短语；未登记的工具返回 `None`。
pub fn tool_title(tool: &ToolPart, done: bool) -> Option<&'static str> {
    if tool_activity(tool) == ProcessActivity::ReadImage {
        return Some("识别图片");
    }
    let label = timeline::tool::tool_label(&tool.name);
    let (live, done_text) = tool_title_table(&label)?;
    Some(if done { done_text } else { live })
}

/// 单个活动类别的中文短语。
fn step_live(kind: ProcessActivity) -> &'static str {
    match kind {
        ProcessActivity::Thinking => "正在分析请求",
        ProcessActivity::Read => "正在读取文件",
        ProcessActivity::ReadImage => "正在读取图片",
        ProcessActivity::Search => "正在搜索代码",
        ProcessActivity::Edit => "正在编辑文件",
        ProcessActivity::Commands => "正在运行命令",
        ProcessActivity::Code => "正在运行代码",
        ProcessActivity::WebSearch => "正在搜索网页",
        ProcessActivity::WebFetch => "正在访问网页",
        ProcessActivity::Subagents => "正在协调子代理",
        ProcessActivity::Plan => "正在更新计划",
        ProcessActivity::Questions => "等待你的操作",
        ProcessActivity::Context => CONTEXT_INJECT,
        ProcessActivity::Memory => "正在处理记忆",
        ProcessActivity::Tools => "正在调用工具",
    }
}

fn step_done(kind: ProcessActivity) -> &'static str {
    match kind {
        ProcessActivity::Thinking => "已完成分析",
        ProcessActivity::Read => "已读取文件",
        ProcessActivity::ReadImage => "已读取图片",
        ProcessActivity::Search => "已搜索代码",
        ProcessActivity::Edit => "已修改文件",
        ProcessActivity::Commands => "已执行命令",
        ProcessActivity::Code => "已运行代码",
        ProcessActivity::WebSearch => "已搜索网页",
        ProcessActivity::WebFetch => "已访问网页",
        ProcessActivity::Subagents => "已协调子代理",
        ProcessActivity::Plan => "已更新计划",
        ProcessActivity::Questions => "已向用户提问",
        ProcessActivity::Context => CONTEXT_INJECT,
        ProcessActivity::Memory => "已处理记忆",
        ProcessActivity::Tools => "已调用工具",
    }
}

/// 一个类别的步骤短语；未归类工具会把工具名直接念出来。
pub fn step_label(kind: ProcessActivity, group: &TimelineGroup, done: bool) -> String {
    if kind == ProcessActivity::Tools
        && !group.uncategorized.is_empty()
        && group.uncategorized.len() <= 2
    {
        let names: Vec<String> = group
            .uncategorized
            .iter()
            .map(|name| tool_name(name).unwrap_or(name.as_str()).to_string())
            .collect();
        return if done {
            format!("已调用{}工具", names.join(STEP_COMMA))
        } else {
            format!("正在调用{}工具", names.join(STEP_COMMA))
        };
    }
    (if done {
        step_done(kind)
    } else {
        step_live(kind)
    })
    .to_string()
}

/// 已结束分组的一行标题，把前三个类别揉成过去式短语。
pub fn process_title(group: &TimelineGroup) -> String {
    let labels: Vec<String> = group
        .counts
        .iter()
        .take(3)
        .map(|item| step_label(item.kind, group, true))
        .collect();
    let Some(first) = labels.first() else {
        return step_done(ProcessActivity::Thinking).to_string();
    };
    let continuation = |label: &str| {
        let mut chars = label.chars();
        match chars.next() {
            Some(head) => format!("{}{}", head.to_lowercase(), chars.as_str()),
            None => String::new(),
        }
    };
    let rest = &labels[1..];
    let Some(second) = rest.first() else {
        return first.clone();
    };
    if rest.len() == 1 {
        let shared =
            first.starts_with(STEP_SHARED_PREFIX) && second.starts_with(STEP_SHARED_PREFIX);
        let tail = if shared {
            &second[STEP_SHARED_PREFIX.len()..]
        } else {
            second.as_str()
        };
        return format!("{first}并{}", continuation(tail));
    }
    let mut parts = vec![first.clone()];
    parts.extend(rest.iter().map(|label| continuation(label)));
    let title = parts.join(STEP_COMMA);
    if group.counts.len() > 3 {
        format!("{title}等")
    } else {
        title
    }
}

/// 运行中分组的当前标题。
pub fn live_title(group: &TimelineGroup) -> String {
    let kind = group
        .running
        .or_else(|| group.counts.first().map(|item| item.kind))
        .unwrap_or(ProcessActivity::Thinking);
    step_label(kind, group, false)
}

/// 活动类别对应的图标名。
pub fn activity_icon(activity: ProcessActivity) -> &'static str {
    match activity {
        ProcessActivity::Thinking => "answer-thinking",
        ProcessActivity::Read | ProcessActivity::ReadImage => "answer-read",
        ProcessActivity::Search => "answer-search",
        ProcessActivity::Edit => "answer-edit",
        ProcessActivity::Commands | ProcessActivity::Code => "answer-console",
        ProcessActivity::WebSearch => "answer-web-search",
        ProcessActivity::WebFetch => "answer-browse",
        ProcessActivity::Subagents => "answer-subagent",
        ProcessActivity::Plan => "answer-list",
        ProcessActivity::Questions | ProcessActivity::Context => "answer-context",
        ProcessActivity::Memory => "tool-memory_save",
        ProcessActivity::Tools => "answer-tool",
    }
}

/// 连续重复步骤折叠行的标题。
pub fn repeat_label(node: Option<&TimelineNode>) -> String {
    match node.map(|node| &node.payload) {
        Some(NodePayload::Tool { tool }) => action_label(action_key(&tool.name)).to_string(),
        Some(NodePayload::Reasoning { .. }) => THINKING.to_string(),
        Some(NodePayload::Notice { notice, text, .. }) => {
            if *notice == Some(timeline::types::NoticeKind::Context) {
                CONTEXT_CHANGE.to_string()
            } else {
                text.to_string()
            }
        }
        _ => "正在调用工具".to_string(),
    }
}

/// 连续重复步骤折叠行的摘要。
pub fn repeat_summary(node: Option<&TimelineNode>) -> Option<String> {
    match node.map(|node| &node.payload) {
        Some(NodePayload::Tool { tool }) => tool_description(tool),
        _ => None,
    }
}

/// 把毫秒时长格式化为中文时长。
pub fn duration_text(ms: i64) -> String {
    let total = ((ms as f64) / 1000.0).round() as i64;
    if total < 60 {
        format!("{total} 秒")
    } else if total < 3600 {
        format!("{} 分钟 {} 秒", total / 60, total % 60)
    } else {
        format!("{} 小时 {} 分", total / 3600, (total / 60) % 60)
    }
}

fn decimal(value: f64) -> String {
    if value >= 100.0 {
        format!("{}", value.round() as i64)
    } else {
        let text = format!("{value:.1}");
        if let Some(stripped) = text.strip_suffix(".0") {
            stripped.to_string()
        } else {
            text
        }
    }
}

/// token 数量的紧凑写法（K / M）。
pub fn compact_tokens(value: i64) -> String {
    let v = value as f64;
    if v >= 999_500.0 {
        format!("{}M", decimal(v / 1_000_000.0))
    } else if v >= 1000.0 {
        format!("{}K", decimal(v / 1000.0))
    } else {
        value.to_string()
    }
}

/// 思考正文在折叠行上的单行摘要。
pub fn reasoning_preview(text: &str, streaming: bool) -> Option<String> {
    let blocks = split_blocks(text);
    let block = if streaming {
        blocks.last().copied()
    } else {
        blocks.first().copied()
    }?;
    let first_line = block.lines().find(|line| !line.trim().is_empty())?;
    let trimmed = first_line.trim_start_matches('#').trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn split_blocks(text: &str) -> Vec<&str> {
    let mut blocks = Vec::new();
    let mut start: Option<usize> = None;
    let mut offset = 0usize;
    for line in text.split_inclusive('\n') {
        let line_start = offset;
        offset += line.len();
        if line.trim().is_empty() {
            if let Some(begin) = start.take() {
                let block = text[begin..line_start].trim_end();
                if !block.trim().is_empty() {
                    blocks.push(block);
                }
            }
        } else if start.is_none() {
            start = Some(line_start);
        }
    }
    if let Some(begin) = start {
        let block = text[begin..].trim_end();
        if !block.trim().is_empty() {
            blocks.push(block);
        }
    }
    blocks
}

/// 去掉 `@session:` 提及，避免会话引用被当成 Markdown 行内代码。
fn strip_mentions(text: &str) -> String {
    let rest = text;
    if !rest.contains("@session:") {
        return rest.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0usize;
    while let Some(found) = text[cursor..].find("@session:") {
        let pos = cursor + found;
        out.push_str(&text[cursor..pos]);
        let after = &text[pos + "@session:".len()..];
        let end = after
            .find(|ch: char| ch.is_whitespace())
            .unwrap_or(after.len());
        cursor = pos + "@session:".len() + end;
    }
    out.push_str(&text[cursor..]);
    out
}

fn has_link(text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'[' {
            if let Some(close) = text[i + 1..].find(']') {
                let close = i + 1 + close;
                let rest = &text[close + 1..];
                if rest.starts_with('(') {
                    if let Some(end) = rest[1..].find(')') {
                        if end > 0 && close > i + 1 {
                            return true;
                        }
                    }
                }
            }
        }
        i += 1;
    }
    false
}

fn starts_with_space(text: &str) -> bool {
    text.starts_with(|ch: char| ch.is_whitespace())
}

/// 文本是否包含需要交给 Markdown 渲染器的语法。
pub fn has_markdown_syntax(text: &str) -> bool {
    let body = strip_mentions(text);
    if body.contains('`')
        || body.contains("**")
        || body.contains("__")
        || body.contains("~~")
        || has_link(&body)
    {
        return true;
    }
    for line in body.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") {
            return true;
        }
        if trimmed.starts_with('#') {
            let hashes = trimmed.chars().take_while(|ch| *ch == '#').count();
            if hashes <= 6 {
                let after = &trimmed[hashes..];
                if starts_with_space(after) && !after.trim().is_empty() {
                    return true;
                }
            }
        }
        if let Some(after) = trimmed.strip_prefix('>') {
            if !after.trim().is_empty() {
                return true;
            }
        }
        for marker in ["- ", "* ", "+ "] {
            if let Some(rest) = trimmed.strip_prefix(marker) {
                if !rest.trim().is_empty() {
                    return true;
                }
            }
        }
        let digits = trimmed.chars().take_while(|ch| ch.is_ascii_digit()).count();
        if digits > 0 {
            if let Some(rest) = trimmed[digits..].strip_prefix('.') {
                if starts_with_space(rest) && !rest.trim().is_empty() {
                    return true;
                }
            }
        }
    }
    false
}

/// 注入上下文块的名称与图标。
pub fn context_block(key: &str) -> Option<(&'static str, &'static str)> {
    Some(match key {
        "system" => ("系统提示词", "answer-context-system"),
        "core/project" => ("项目上下文", "answer-context-project"),
        "session" => ("会话上下文", "answer-context-session"),
        "memory" => ("记忆", "answer-memory"),
        "memory/protocol" => ("记忆规则", "answer-context-memory-rules"),
        "core/language" => ("语言要求", "answer-context-language"),
        "core/date" => ("日期", "answer-context-date"),
        "core/environment" => ("运行环境", "answer-context-environment"),
        "core/instructions" => ("指令文件", "answer-context-instructions"),
        "core/mcp-guidance" => ("MCP 说明", "answer-context-mcp"),
        "core/skill-guidance" => ("技能说明", "answer-context-skills"),
        "core/codemode" => ("代码模式", "answer-context-code"),
        "core/reference-guidance" => ("引用说明", "answer-context-references"),
        "core/model-identity" => ("模型标识", "answer-context-model"),
        "core/tool-guidance" => ("工具使用指引", "answer-context-tools"),
        "core/tool-economy" => ("工具调用节制", "answer-context-tool-economy"),
        _ => return None,
    })
}

/// 未知上下文块的显示名：去掉 `api/` 前缀。
pub fn untitled_source(key: &str) -> String {
    key.strip_prefix("api/").unwrap_or(key).to_string()
}

/// 代理显示名：首字母大写，其余保持原样。
pub fn agent_label(agent: &str, visible: bool) -> String {
    if !visible || agent.is_empty() {
        return String::new();
    }
    let mut chars = agent.chars();
    match chars.next() {
        Some(head) => format!("{}{}", head.to_uppercase(), chars.as_str()),
        None => String::new(),
    }
}
