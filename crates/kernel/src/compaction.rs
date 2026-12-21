// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 会话上下文压缩（对应 TS `SessionCompaction`）。
//!
//! 上下文超过模型窗口阈值（或手动请求）时，把较早的对话总结成一条
//! `<conversation-checkpoint>` 系统消息写回时间线；之后发给模型的上下文
//! 从该 checkpoint 开始（见 `Session::context_messages`）。

use std::path::PathBuf;
use std::sync::Arc;

use protocol::config::{CompactionBuffer, ConfigInfo};
use protocol::event::Event;
use protocol::id::SessionId;
use protocol::message::{ContentPart, Message, Role};
use protocol::model::{ModelInfo, ModelLimit};
use serde_json::json;

use crate::bus::EventBus;
use crate::credential::CredentialService;
use crate::error::{KernelError, ProviderFailure};
use crate::model::{stream_text, ModelCatalog, ModelResolver, ResolvedModel};
use crate::provider::{ModelProvider, ProviderCatalog, ProviderRegistry};
use crate::session::Session;
use crate::store::SessionStore;

/// 未知模型窗口时假定的上下文大小（TS `UNKNOWN_WINDOW`）。
const UNKNOWN_WINDOW: u64 = 200_000;
/// 窗口至少预留的空闲 token（TS `RESERVE_MIN`）。
const RESERVE_MIN: u64 = 16_000;
/// 默认自动压缩预留的窗口比例（TS `RESERVE_SHARE`）。
const RESERVE_SHARE: f64 = 0.15;
/// 默认保留的最近消息 token 数。
const DEFAULT_KEEP: u64 = 15_000;
/// 单条 transcript 消息的字符上限（TS `TRANSCRIPT_CLIP`）。
const TRANSCRIPT_CLIP: usize = 2_000;
/// 摘要 transcript 占输入窗口的比例，取 TS 建议区间的中值。
const TRANSCRIPT_SHARE: f64 = 0.5;

const SUMMARY_INTRO: &str = "You MUST summarize the conversation below into a structured summary that will be given to another agent to resume the work.";

const SUMMARY_SCOPE: &str = "Summarize only what the user and the assistant said and did. Leave out instructions and setup the assistant was given rather than told by the user: repository conventions, instruction files such as AGENTS.md, and environment details like the session ID. The next agent receives current versions of all of these separately.";

const SUMMARY_TEMPLATE: &str = r#"You MUST use this format for your response (you may omit sections that aren't applicable). Do not include the <template> tags in your response.
<template>
## Objective
- [one or two brief sentences describing what the user is trying to accomplish]

## Requirements
- [constraints, preferences, requirements, and scope boundaries stated by the user, or "(none)"]

## Decisions
- [decisions already made and why, or "(none)"]

## Work State
Break the objective into smaller goals and report which are completed, which are being worked on, and which are blocked.
### Completed
- [goals that have been completed; otherwise "(none)"]

### Active
- [goals currently being worked on; otherwise "(none)"]

### Blocked
- [anything blocking progress, and why; otherwise "(none)"]

## Next Move
1. [ordered list of next actions, or "(none)"]

## Relevant Files
List the files and directories, other than the current working directory, that another agent would need to open to continue this work. Include at most 15, most important first. Do not list every file that was read or changed. Include paths outside the current working directory when relevant. If none, write "(none)".
- `[file or directory path]`: [brief reason it matters]

## Important Context
- [facts the next agent cannot continue without and cannot easily find on its own; or "(none)"]
</template>"#;

const SUMMARY_RULES: &str = r#"Rules:
- Keep each section concise. Use terse, single-line bullets, not prose paragraphs or nested lists.
- Prefer short references over detailed restatement. It is fine to leave out information the next agent can recover from the code or the files listed above.
- Preserve exact file paths, symbols, commands, error strings, URLs, and identifiers.
- Carry forward only user questions or requests that remain unanswered or require further action. Do not repeat ones that newer history has answered or resolved. Preserve exact wording when carrying one forward.
- Preserve consequential workflow state, including whether changes are uncommitted, committed, pushed, under review, or merged.
- Do not mention the summary process or that context was compacted."#;

const SUMMARY_FOOTER: &str = "Do not continue the task or call tools.\n\nReturn only the structured summary in the requested format. Do not include a preamble, explanation, or other commentary.";

const NUDGE: &str = "The previous response did not fill in the required summary template. Do not call tools. Return the summary as text using the exact section headings from the template.";

/// 压缩任务所需的内核依赖快照；由 `Runtime` 收集并克隆进后台任务。
#[derive(Clone)]
pub(crate) struct CompactionDeps {
    pub(crate) info: ConfigInfo,
    pub(crate) store: Arc<dyn SessionStore>,
    pub(crate) bus: EventBus,
    pub(crate) providers: ProviderCatalog,
    pub(crate) models: ModelCatalog,
    pub(crate) credentials: CredentialService,
    pub(crate) registry: ProviderRegistry,
    pub(crate) home: Option<PathBuf>,
}

/// 本次压缩的触发来源。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CompactionReason {
    Auto,
    Manual,
}

impl CompactionReason {
    fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Manual => "manual",
        }
    }
}

/// 估算文本 token 数（TS `Token.estimate`：字符数 / 4 四舍五入）。
pub(crate) fn estimate_tokens(text: &str) -> u64 {
    (text.chars().count() as f64 / 4.0).round() as u64
}

/// 回合开始前判断当前上下文是否超过自动压缩阈值。
pub(crate) fn should_compact(
    session: &Session,
    model: &ModelInfo,
    info: &ConfigInfo,
) -> bool {
    let compaction = info.compaction.as_ref();
    if compaction.and_then(|config| config.auto) == Some(false) {
        return false;
    }
    let messages = session.context_messages();
    if messages.len() < 2
        || !messages
            .iter()
            .any(|message| message.role == Role::Assistant)
    {
        return false;
    }
    let window = input_window(&model.limit);
    let buffer = compaction.and_then(|config| config.buffer.as_ref());
    let Some(ceiling) = ceiling(window, buffer) else {
        return false;
    };
    let total: u64 = messages.iter().map(estimate_message).sum();
    total >= ceiling
}

/// 执行一次压缩；成功追加 checkpoint 返回 `Ok(true)`，无需压缩返回 `Ok(false)`。
pub(crate) async fn compact(
    deps: CompactionDeps,
    session_id: &SessionId,
    reason: CompactionReason,
) -> Result<bool, KernelError> {
    let session = deps
        .store
        .load(session_id)?
        .ok_or_else(|| KernelError::SessionNotFound(session_id.clone()))?;
    if session.archived {
        return Err(KernelError::SessionArchived(session_id.clone()));
    }
    let Some(split) = prepare_split(&session, keep_tokens(&deps.info)) else {
        return Ok(false);
    };

    let preferred = crate::agent::get(
        &deps.info,
        deps.home.as_deref(),
        "summary",
    )
    .and_then(|agent| agent.model)
    .map(protocol::model::ModelRef::from);
    let model = {
        let resolver = ModelResolver::new(
            &deps.models,
            &deps.providers,
            &deps.credentials,
        );
        match resolver.resolve(preferred.or_else(|| session.model.clone())) {
            Ok(Some(model)) => Ok(Some(model)),
            Ok(None) => resolver.resolve(None),
            Err(error) => Err(error),
        }
    };
    let resolved = match model.and_then(|model| {
        model.ok_or(KernelError::ModelNotConfigured)
    }) {
        Ok(model) => model,
        Err(error) => {
            record_failure(
                &deps,
                session_id,
                reason.as_str(),
                &error.to_string(),
            );
            return Err(error);
        }
    };

    deps.bus.record(
        deps.store.as_ref(),
        session_id,
        "session.compaction.started",
        json!({ "sessionID": session_id, "reason": reason.as_str() }),
    )?;

    let transcript = render_transcript(
        &split.earlier,
        split.previous.as_deref(),
        transcript_budget(&resolved.selected.limit),
    );
    let provider = deps
        .registry
        .get(&resolved.selected.provider_id)
        .unwrap_or_else(|| crate::provider::adapter(resolved.vendor));
    let summary = match summarize(provider.as_ref(), &resolved, &transcript)
        .await
    {
        Ok(summary) => summary,
        Err(error) => {
            record_failure(
                &deps,
                session_id,
                reason.as_str(),
                &error.to_string(),
            );
            return Err(error);
        }
    };

    let summary = summary.trim();
    let checkpoint_text = format!(
        "<conversation-checkpoint>\n<summary>\n{summary}\n</summary>\n</conversation-checkpoint>"
    );
    let checkpoint = Message {
        id: crate::ids::message_id(),
        role: Role::System,
        parts: vec![ContentPart::Text {
            text: checkpoint_text,
        }],
        created_at: crate::clock::now_millis(),
    };
    let mut messages = vec![checkpoint.clone()];
    messages.extend(split.kept);
    deps.store.replace_messages(
        session_id,
        &messages,
        crate::clock::now_millis(),
    )?;
    deps.bus.emit(
        deps.store.as_ref(),
        session_id,
        Event::MessageAppended {
            session_id: session_id.clone(),
            message: checkpoint,
        },
    )?;
    deps.bus.record(
        deps.store.as_ref(),
        session_id,
        "session.compaction.ended",
        json!({
            "sessionID": session_id,
            "reason": reason.as_str(),
            "model": {
                "providerID": &resolved.selected.provider_id,
                "model": &resolved.selected.id,
            },
            "text": summary,
        }),
    )?;
    Ok(true)
}

/// 拆分为待摘要的更早消息与保留的最近消息；无可压缩内容时返回 `None`。
struct Split {
    earlier: Vec<Message>,
    kept: Vec<Message>,
    previous: Option<String>,
}

fn prepare_split(session: &Session, keep: u64) -> Option<Split> {
    let start = session.context_start();
    let previous = session
        .messages
        .get(start)
        .filter(|message| message.role == Role::System)
        .map(|message| summary_body(&message_text(message)));
    let messages: Vec<Message> = session.messages[start..]
        .iter()
        .filter(|message| message.role != Role::System)
        .cloned()
        .collect();
    if !messages
        .iter()
        .any(|message| message.role == Role::Assistant)
    {
        return None;
    }
    let keep_start = recent_start(&messages, keep);
    Some(Split {
        earlier: messages[..keep_start].to_vec(),
        kept: messages[keep_start..].to_vec(),
        previous,
    })
}

/// 返回保留原样发送的最近消息起点；等于消息总数时表示全部摘要、不保留 tail。
fn recent_start(messages: &[Message], keep: u64) -> usize {
    if messages.is_empty() {
        return 0;
    }
    // 从末尾累加保留不超过 `keep` 的消息，至少为最新一条留出位置。
    let mut total = 0u64;
    let mut start = messages.len();
    while start > 0 {
        let next = total + estimate_message(&messages[start - 1]);
        if next > keep {
            break;
        }
        total = next;
        start -= 1;
    }
    let dropped = start.min(messages.len() - 1);
    // 对齐到 user 边界，让助手工具调用与结果留在同一段。
    if let Some(index) = messages[..=dropped]
        .iter()
        .rposition(|message| message.role == Role::User)
        .filter(|index| *index > 0)
    {
        return index;
    }
    // 全部放得下时只保留最新一轮，避免在摘要旁重复整段对话。
    if let Some(index) = messages
        .iter()
        .rposition(|message| message.role == Role::User)
        .filter(|index| *index > 0)
    {
        return index;
    }
    // 只有一轮对话：全部摘要并丢弃 tail；没有记录之前摘要的保留文本，因此不复用 0。
    messages.len()
}

fn keep_tokens(info: &ConfigInfo) -> u64 {
    info.compaction
        .as_ref()
        .and_then(|config| config.keep.as_ref())
        .and_then(|keep| keep.tokens)
        .unwrap_or(DEFAULT_KEEP)
}

/// 从 `<conversation-checkpoint>` 包装中取出摘要正文，供后续压缩引用。
fn summary_body(text: &str) -> String {
    text.split_once("<summary>")
        .and_then(|(_, rest)| rest.split_once("</summary>"))
        .map_or_else(
            || text.trim().to_owned(),
            |(body, _)| body.trim().to_owned(),
        )
}

fn record_failure(
    deps: &CompactionDeps,
    session_id: &SessionId,
    reason: &str,
    message: &str,
) {
    let _ = deps.bus.record(
        deps.store.as_ref(),
        session_id,
        "session.compaction.failed",
        json!({
            "sessionID": session_id,
            "reason": reason,
            "error": {
                "type": "compaction.failed",
                "message": message,
            },
        }),
    );
}

async fn summarize(
    provider: &dyn ModelProvider,
    resolved: &ResolvedModel,
    transcript: &str,
) -> Result<String, KernelError> {
    let mut messages = vec![user_message(build_prompt(transcript))];
    let reply = request_summary(provider, resolved, messages.clone())
        .await?;
    if summary_filled(&reply) {
        return Ok(reply);
    }
    messages.push(user_message(NUDGE.to_owned()));
    let retry = request_summary(provider, resolved, messages).await?;
    if summary_filled(&retry) {
        return Ok(retry);
    }
    Err(KernelError::Provider(ProviderFailure::protocol(
        "Compaction summary did not match the required template",
    )))
}

async fn request_summary(
    provider: &dyn ModelProvider,
    resolved: &ResolvedModel,
    messages: Vec<Message>,
) -> Result<String, KernelError> {
    let request = resolved.request(
        crate::agent::PROMPT_SUMMARY.to_owned(),
        messages,
        Vec::new(),
    );
    stream_text(provider, request).await
}

fn summary_filled(text: &str) -> bool {
    text.contains("## Objective") && text.contains("## Work State")
}

fn user_message(text: String) -> Message {
    Message {
        id: crate::ids::message_id(),
        role: Role::User,
        parts: vec![ContentPart::Text { text }],
        created_at: crate::clock::now_millis(),
    }
}

fn build_prompt(transcript: &str) -> String {
    let parts = [
        SUMMARY_INTRO,
        SUMMARY_SCOPE,
        SUMMARY_TEMPLATE,
        SUMMARY_RULES,
        SUMMARY_FOOTER,
    ];
    format!("{}\n\nConversation:\n{transcript}", parts.join("\n\n"))
}

fn render_transcript(
    messages: &[Message],
    previous: Option<&str>,
    budget: usize,
) -> String {
    let mut blocks: Vec<String> = Vec::new();
    if let Some(summary) = previous.filter(|text| !text.is_empty()) {
        let label = format!("[Previous summary]: {summary}");
        blocks.push(clip_text(&label, TRANSCRIPT_CLIP));
    }
    blocks.extend(messages.iter().filter_map(render_message));

    // 超预算时丢弃最早的整条消息，最新内容优先保留。
    let mut selected: Vec<&str> = Vec::new();
    let mut used = 0usize;
    for block in blocks.iter().rev() {
        let size = block.chars().count() + 2;
        if !selected.is_empty() && used + size > budget {
            break;
        }
        used += size;
        selected.push(block.as_str());
    }
    selected.reverse();
    let omitted = blocks.len() - selected.len();
    let mut transcript = String::new();
    if omitted > 0 {
        transcript.push_str(&format!(
            "[{omitted} older messages omitted]\n\n"
        ));
    }
    transcript.push_str(&selected.join("\n\n"));
    transcript
}

fn render_message(message: &Message) -> Option<String> {
    if message.role == Role::System {
        return None;
    }
    let lines: Vec<String> = message
        .parts
        .iter()
        .filter_map(|part| render_part(message.role, part))
        .collect();
    if lines.is_empty() {
        return None;
    }
    Some(clip_text(&lines.join("\n"), TRANSCRIPT_CLIP))
}

fn render_part(role: Role, part: &ContentPart) -> Option<String> {
    match part {
        ContentPart::Text { text } => (!text.is_empty())
            .then(|| format!("[{}]: {text}", role_label(role))),
        ContentPart::Reasoning { text } => (!text.is_empty())
            .then(|| format!("[Assistant thinking]: {text}")),
        ContentPart::File { uri, mime, .. } => {
            Some(format!("[Attached {mime}: {uri}]"))
        }
        ContentPart::ToolCall(call) => Some(format!(
            "[Assistant tool call]: {}({})",
            call.name, call.arguments
        )),
        ContentPart::ToolResult(result) => {
            let label = if result.is_error {
                "Tool error"
            } else {
                "Tool result"
            };
            Some(format!("[{label}]: {}", result.content))
        }
    }
}

fn role_label(role: Role) -> &'static str {
    match role {
        Role::System => "System",
        Role::User => "User",
        Role::Assistant => "Assistant",
        Role::Tool => "Tool",
    }
}

fn message_text(message: &Message) -> String {
    message
        .parts
        .iter()
        .filter_map(|part| match part {
            ContentPart::Text { text } => Some(text.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// 头尾各保留一半字符，避免截断时丢掉最新结论。
fn clip_text(text: &str, max: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= max {
        return text.to_owned();
    }
    let half = max / 2;
    let omitted = chars.len() - max;
    let head: String = chars[..half].iter().collect();
    let tail: String = chars[chars.len() - half..].iter().collect();
    format!("{head}\n[… {omitted} characters omitted …]\n{tail}")
}

fn transcript_budget(limit: &ModelLimit) -> usize {
    let window = input_window(limit);
    (window as f64 * TRANSCRIPT_SHARE * 4.0) as usize
}

fn input_window(limit: &ModelLimit) -> u64 {
    let context = if limit.context == 0 {
        UNKNOWN_WINDOW
    } else {
        limit.context
    };
    match limit.input {
        Some(input) if input > 0 => input.min(context),
        _ => context,
    }
}

fn ceiling(window: u64, buffer: Option<&CompactionBuffer>) -> Option<u64> {
    if window == 0 {
        return None;
    }
    let buffer_tokens = match buffer {
        Some(CompactionBuffer::Percent(value)) => {
            percent_tokens(window, value)
        }
        Some(CompactionBuffer::Tokens(tokens)) => Some(*tokens),
        None => None,
    };
    if let Some(tokens) = buffer_tokens.filter(|tokens| *tokens < window) {
        return Some(window - tokens);
    }
    let share = (window as f64 * RESERVE_SHARE).floor() as u64;
    let minimum = if window >= 2 * RESERVE_MIN {
        RESERVE_MIN
    } else {
        0
    };
    Some(window - share.max(minimum))
}

fn percent_tokens(window: u64, value: &str) -> Option<u64> {
    let trimmed = value.trim();
    let number = trimmed.strip_suffix('%').unwrap_or(trimmed).trim();
    let percent: f64 = number.parse().ok()?;
    if !percent.is_finite() || percent < 0.0 {
        return None;
    }
    Some((window as f64 * percent / 100.0).round() as u64)
}

fn estimate_message(message: &Message) -> u64 {
    message.parts.iter().map(estimate_part).sum()
}

fn estimate_part(part: &ContentPart) -> u64 {
    match part {
        ContentPart::Text { text } | ContentPart::Reasoning { text } => {
            estimate_tokens(text)
        }
        ContentPart::File { mime, .. } => estimate_media(mime),
        ContentPart::ToolCall(call) => {
            let arguments = call.arguments.to_string();
            estimate_tokens(&format!("{}{arguments}", call.name))
        }
        ContentPart::ToolResult(result) => {
            estimate_tokens(&result.content)
        }
    }
}

fn estimate_media(mime: &str) -> u64 {
    let mime = mime.to_ascii_lowercase();
    if mime.starts_with("image/") {
        1_500
    } else if mime == "application/pdf" {
        2_000
    } else {
        0
    }
}
