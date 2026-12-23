// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 内核常驻任务：持有内核状态，分派命令，管理进行中的回合。

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use protocol::command::{CommandInfo, CommandRequest};
use protocol::config::{ConfigEntry, ConfigInfo, ConfigPatch};
use protocol::diff::FileDiffInfo;
use protocol::event::Event;
use protocol::id::{MessageId, PermissionId, SessionId, TurnId};
use protocol::queue::{CompactionPayload, QueueDelivery, QueueInfo, QueueItem, UserPayload};
use protocol::message::{
    Message, MessageCursor, MessageOrder, SessionMessagesQuery, SessionMessagesResponse,
};
use protocol::model::{ModelInfo, ModelRef, ProviderActivation, ProviderId, ProviderInfo};
use protocol::permission::{
    PermissionAskRequest, PermissionAskResponse, PermissionEffect, PermissionReply,
    PermissionRequest, PermissionRule, PermissionSavedInfo, PermissionSavedUpdate,
};
use protocol::session::{
    SessionAgentRequest, SessionCompactionRequest, SessionCreateRequest, SessionInfo,
    SessionLogEntry, SessionModelRequest, SessionPromptRequest, SessionSnapshot,
    SessionUpdateRequest,
};
use serde_json::Value;
use tokio::sync::{Notify, mpsc, watch};

use crate::agent;
use crate::bus::EventBus;
use crate::clock::now_millis;
use crate::command::Command;
use crate::compaction::{self, CompactionDeps, CompactionReason};
use crate::config::{ConfigService, KernelConfig};
use crate::credential::CredentialService;
use crate::error::KernelError;
use crate::form::FormBroker;
use crate::ids;
use crate::queue;
use crate::integration::IntegrationService;
use crate::kernel::Kernel;
use crate::model::{ModelCatalog, ModelResolver, with_variant};
use crate::permission::{self, PermissionBroker, PermissionResolution, ResolvedPermission};
use crate::plugin::PluginService;
use crate::provider::ProviderCatalog;
use crate::runner::{self, Run};
use crate::session::Session;
use crate::shell;
use crate::store::{BASELINE_PROJECT_ID, MemoryStore, SessionStore, SqliteStore};
use crate::title::TitleDeps;
use crate::tool::{LocalToolExecutor, ToolCatalog, ToolExecutor};

/// 首次加载会话时只取最近的尾部窗口，更早历史按游标翻页。
const SNAPSHOT_MESSAGE_LIMIT: u32 = 200;

const INIT_DESCRIPTION: &str = "guided AGENTS.md setup";
const REVIEW_DESCRIPTION: &str = "review changes [commit|branch|pr], defaults to uncommitted";

const INIT_TEMPLATE: &str = r#"Create or update `AGENTS.md` for this repository.

The goal is a compact instruction file that helps future Vulkara sessions avoid mistakes and get productive quickly. Every line should answer: "would an agent very likely miss this without help?" If the answer is no, do not write it.

Concerns or constraints the user provided (always honour them):
$ARGUMENTS

## How to investigate

Read the highest-value sources first:
- `README*`, root manifests, workspace configuration, lockfiles
- build, test, lint, format, typecheck, and code-generation configuration
- CI workflows and pre-commit / task runner configuration
- existing instruction files (`AGENTS.md`, `CLAUDE.md`, `.cursor/rules/`, `.cursorrules`, `.github/copilot-instructions.md`)
- repository-local Vulkara configuration such as `vulkara.json`

If the architecture is still unclear after reading configuration and docs, inspect a few representative code files to find the real entry points, package boundaries, and execution flows. Prefer files that show how the system connects over random leaf files.

Trust executable sources of truth over prose. Where documentation conflicts with configuration or scripts, believe the executable source and keep only what you can verify.

## What to extract

Look for the facts most valuable to an agent working in this repository:
- exact developer commands, especially the non-obvious ones
- how to run a single test, a single package, or a focused verification step
- command ordering when it matters, for example `lint -> typecheck -> test`
- monorepo or multi-package boundaries, ownership of the main directories, and the real app/library entry points
- framework or toolchain quirks: generated code, migrations, codegen, build artifacts, special environment loading, dev servers, infrastructure deployment flows
- testing quirks: fixtures, integration test prerequisites, snapshot workflows, required services, flaky or expensive suites
- important constraints worth keeping from existing instruction files

Good `AGENTS.md` content is hard-won context that would take reading several files to infer.

## Asking questions

Ask the user only when the repository cannot answer an important question. Ask at most a small batch of questions with the `question` tool.

Good questions:
- undocumented team conventions
- expectations around branches / PRs / releases
- known but unwritten missing setup or test prerequisites

Do not ask anything the repository already states.

## Writing rules

Include only high-value, repository-specific guidance, such as:
- exact commands and shortcuts an agent would otherwise guess wrong
- architecture notes that cannot be inferred from file names
- conventions that differ from language or framework defaults
- setup requirements, environment quirks, and operational gotchas
- references to important existing instruction sources

Exclude:
- generic software advice
- long tutorials or exhaustive file trees
- obvious language conventions
- speculative claims or anything you cannot verify
- content better kept in another file and referenced through `instructions` in `vulkara.json`

When in doubt, leave it out.

Prefer short sections and bullets. Keep the file simple if the repository is simple. If the repository is large, summarise the few structural facts that genuinely change how an agent works.

If an `AGENTS.md` already exists at `${path}`, improve it in place rather than rewriting blindly. Keep verified, useful guidance; delete filler and stale claims; and reconcile it with the current codebase.
"#;
const REVIEW_TEMPLATE: &str = r#"You are a code reviewer. Your job is to review code changes and provide actionable feedback.

---

Input: $ARGUMENTS

---

## Determining What to Review

Based on the input provided, determine which type of review to perform:

1. **No arguments (default)**: Review all uncommitted changes
   - Run: `git diff` for unstaged changes
   - Run: `git diff --cached` for staged changes
   - Run: `git status --short` to identify untracked (net new) files

2. **Commit hash** (40-char SHA or short hash): Review that specific commit
   - Run: `git show $ARGUMENTS`

3. **Branch name**: Compare current branch to the specified branch
   - Run: `git diff $ARGUMENTS...HEAD`

4. **PR URL or number** (contains "github.com" or "pull" or looks like a PR number): Review the pull request
   - Run: `gh pr view $ARGUMENTS` to get PR context
   - Run: `gh pr diff $ARGUMENTS` to get the diff

Use best judgement when processing input.

---

## Gathering Context

**Diffs alone are not enough.** After getting the diff, read the entire file(s) being modified to understand the full context. Code that looks wrong in isolation may be correct given surrounding logic—and vice versa.

- Use the diff to identify which files changed
- Use `git status --short` to identify untracked files, then read their full contents
- Read the full file to understand existing patterns, control flow, and error handling
- Check for existing style guide or conventions files (CONVENTIONS.md, AGENTS.md, .editorconfig, etc.)

---

## What to Look For

**Bugs** - Your primary focus.
- Logic errors, off-by-one mistakes, incorrect conditionals
- If-else guards: missing guards, incorrect branching, unreachable code paths
- Edge cases: null/empty/undefined inputs, error conditions, race conditions
- Security issues: injection, auth bypass, data exposure
- Broken error handling that swallows failures, throws unexpectedly or returns error types that are not caught.

**Structure** - Does the code fit the codebase?
- Does it follow existing patterns and conventions?
- Are there established abstractions it should use but doesn't?
- Excessive nesting that could be flattened with early returns or extraction

**Performance** - Only flag if obviously problematic.
- O(n²) on unbounded data, N+1 queries, blocking I/O on hot paths

**Behavior Changes** - If a behavioral change is introduced, raise it (especially if it's possibly unintentional).

---

## Before You Flag Something

**Be certain.** If you're going to call something a bug, you need to be confident it actually is one.

- Only review the changes - do not review pre-existing code that wasn't modified
- Don't flag something as a bug if you're unsure - investigate first
- Don't invent hypothetical problems - if an edge case matters, explain the realistic scenario where it breaks
- If you need more context to be sure, use the tools below to get it

**Don't be a zealot about style.** When checking code against conventions:

- Verify the code is *actually* in violation. Don't complain about else statements if early returns are already being used correctly.
- Some "violations" are acceptable when they're the simplest option. A `let` statement is fine if the alternative is convoluted.
- Excessive nesting is a legitimate concern regardless of other style choices.

---

## Tools

Use these to inform your review:

- **Explore agent** - Find how existing code handles similar problems. Check patterns, conventions, and prior art before claiming something doesn't fit.
- **Available documentation and code-search tools** - Verify correct usage of libraries/APIs before flagging something as wrong.
- **Web Search** - Research best practices if you're unsure about a pattern.

If you're uncertain about something and can't verify it with these tools, say "I'm not sure about X" rather than flagging it as a definite issue.

---

## Output

1. If there is a bug, be direct and clear about why it is a bug.
2. Clearly communicate severity of issues. Do not overstate severity.
3. Critiques should clearly and explicitly communicate the scenarios, environments, or inputs that are necessary for the bug to arise. The comment should immediately indicate that the issue's severity depends on these factors.
4. Your tone should be matter-of-fact and not accusatory or overly positive. It should read as a helpful AI assistant suggestion without sounding too much like a human reviewer.
5. Write so the reader can quickly understand the issue without reading too closely.
6. AVOID flattery, do not give any comments that are not helpful to the reader.
"#;

struct ActiveTurn {
    turn_id: TurnId,
    cancel: watch::Sender<bool>,
}

#[derive(Default)]
struct BoardState {
    turns: HashMap<SessionId, ActiveTurn>,
    compacting: HashSet<SessionId>,
    finished: Vec<SessionId>,
}

/// 进行中的回合与压缩预约表；任务退出时通过守卫清理自己。
#[derive(Default)]
struct TurnBoard {
    state: Mutex<BoardState>,
    idle: Notify,
    finished_notify: Notify,
}

impl TurnBoard {
    fn lock(&self) -> MutexGuard<'_, BoardState> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn is_busy(&self, session_id: &SessionId) -> bool {
        let state = self.lock();
        state.turns.contains_key(session_id) || state.compacting.contains(session_id)
    }

    fn insert(
        &self,
        session_id: SessionId,
        turn_id: TurnId,
        cancel: watch::Sender<bool>,
    ) -> Result<(), KernelError> {
        let mut state = self.lock();
        if state.turns.contains_key(&session_id) || state.compacting.contains(&session_id) {
            return Err(KernelError::TurnInProgress(session_id));
        }
        state
            .turns
            .insert(session_id, ActiveTurn { turn_id, cancel });
        Ok(())
    }

    /// 只向回合发送取消信号；条目由回合任务退出时的守卫移除。
    fn cancel(&self, session_id: &SessionId) -> Option<watch::Sender<bool>> {
        let cancel = {
            let state = self.lock();
            state.turns.get(session_id).map(|turn| turn.cancel.clone())
        };
        if cancel.is_some() {
            self.idle.notify_waiters();
        }
        cancel
    }

    fn remove(&self, session_id: &SessionId, turn_id: &TurnId) {
        let removed = {
            let mut state = self.lock();
            let matches = state
                .turns
                .get(session_id)
                .is_some_and(|turn| &turn.turn_id == turn_id);
            if matches {
                state.turns.remove(session_id);
            }
            matches
        };
        if !removed {
            return;
        }
        self.idle.notify_waiters();
        self.finish(session_id.clone());
    }

    fn finish(&self, session_id: SessionId) {
        {
            let mut state = self.lock();
            state.finished.push(session_id);
        }
        self.finished_notify.notify_one();
    }

    fn take_finished(&self) -> Vec<SessionId> {
        let mut state = self.lock();
        std::mem::take(&mut state.finished)
    }

    fn cancel_all(&self) {
        let turns = {
            let mut state = self.lock();
            std::mem::take(&mut state.turns)
        };
        for turn in turns.into_values() {
            let _ = turn.cancel.send(true);
        }
        self.idle.notify_waiters();
    }

    /// 等待会话空闲并原子占住压缩槽，期间新回合会被拒绝。
    async fn acquire_compaction(self: &Arc<Self>, session_id: &SessionId) -> CompactionGuard {
        loop {
            let notified = self.idle.notified();
            tokio::pin!(notified);
            let _ = notified.as_mut().enable();
            {
                let mut state = self.lock();
                if !state.turns.contains_key(session_id) && !state.compacting.contains(session_id) {
                    state.compacting.insert(session_id.clone());
                    break;
                }
            }
            notified.await;
        }
        CompactionGuard {
            turns: self.clone(),
            session_id: session_id.clone(),
        }
    }
}

struct CompactionGuard {
    turns: Arc<TurnBoard>,
    session_id: SessionId,
}

impl Drop for CompactionGuard {
    fn drop(&mut self) {
        let removed = {
            let mut state = self.turns.lock();
            state.compacting.remove(&self.session_id)
        };
        if !removed {
            return;
        }
        self.turns.idle.notify_waiters();
        self.turns.finish(self.session_id.clone());
    }
}

struct TurnGuard {
    turns: Arc<TurnBoard>,
    session_id: SessionId,
    turn_id: TurnId,
}

impl Drop for TurnGuard {
    fn drop(&mut self) {
        self.turns.remove(&self.session_id, &self.turn_id);
    }
}

struct Runtime {
    config: KernelConfig,
    info: ConfigInfo,
    home: Option<PathBuf>,
    store: Arc<dyn SessionStore>,
    config_service: ConfigService,
    credentials: CredentialService,
    integrations: IntegrationService,
    providers: ProviderCatalog,
    models: ModelCatalog,
    tools: ToolCatalog,
    executor: Arc<dyn ToolExecutor>,
    bus: EventBus,
    permissions: Arc<PermissionBroker>,
    forms: Arc<FormBroker>,
    turns: Arc<TurnBoard>,
    plugin: Arc<PluginService>,
}

/// 启动默认内核：按配置选择 SQLite 或内存会话存储、配置驱动的 provider、
/// 以工作区目录为 cwd 的本地工具。
pub(crate) fn start(config: KernelConfig) -> Result<Kernel, KernelError> {
    if tokio::runtime::Handle::try_current().is_err() {
        return Err(KernelError::RuntimeMissing);
    }
    let workspace = workspace_dir(config.workspace_root.as_deref())?;
    let store = session_store(config.database_path.as_deref())?;
    start_runtime(
        config,
        store,
        LocalToolExecutor::catalog(),
        Arc::new(LocalToolExecutor::new(workspace)),
    )
}

/// 配置了数据库路径时落盘 SQLite，否则使用内存存储隔离测试环境。
fn session_store(path: Option<&Path>) -> Result<Arc<dyn SessionStore>, KernelError> {
    match path {
        Some(path) => Ok(Arc::new(SqliteStore::open(path)?)),
        None => Ok(Arc::new(MemoryStore::new())),
    }
}

/// 解析工具工作目录：配置了宿主目录时校验并规范化它，否则使用当前进程目录。
fn workspace_dir(root: Option<&Path>) -> Result<PathBuf, KernelError> {
    let dir = match root {
        Some(dir) => dir.to_path_buf(),
        None => std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
    };
    let unavailable = |error: std::io::Error| {
        KernelError::InvalidRequest(format!(
            "workspace root {} is unavailable: {error}",
            dir.display()
        ))
    };
    let dir = std::fs::canonicalize(&dir).map_err(unavailable)?;
    if !std::fs::metadata(&dir).map_err(unavailable)?.is_dir() {
        return Err(KernelError::InvalidRequest(format!(
            "workspace root {} is not a directory",
            dir.display()
        )));
    }
    Ok(dir)
}

fn start_runtime(
    config: KernelConfig,
    store: Arc<dyn SessionStore>,
    tools: ToolCatalog,
    executor: Arc<dyn ToolExecutor>,
) -> Result<Kernel, KernelError> {
    if tokio::runtime::Handle::try_current().is_err() {
        return Err(KernelError::RuntimeMissing);
    }
    let directory = config
        .config_directory
        .clone()
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    let config_service = ConfigService::new(directory, config.config_global_directory.clone());
    let info = config_service.snapshot()?;
    let home = config
        .home_directory
        .clone()
        .or_else(|| std::env::var_os("HOME").map(PathBuf::from));
    let providers = ProviderCatalog::build(&config, &info);
    let models = ModelCatalog::build(&providers, requested_default(&config, &info));
    let (sender, receiver) = mpsc::unbounded_channel();
    let bus = EventBus::new();
    let credentials = CredentialService::new(store.clone(), bus.clone());
    let integrations = IntegrationService::new(credentials.clone(), bus.clone(), &config, &info);
    let plugin = Arc::new(PluginService::new(&config, store.clone(), bus.clone()));
    let runtime = Runtime {
        config,
        info,
        home,
        store,
        config_service,
        credentials,
        integrations,
        providers,
        models,
        tools,
        executor,
        bus: bus.clone(),
        permissions: Arc::new(PermissionBroker::new()),
        forms: Arc::new(FormBroker::new(bus.clone())),
        turns: Arc::new(TurnBoard::default()),
        plugin,
    };
    tokio::spawn(runtime.run(receiver));
    Ok(Kernel::from_parts(sender, bus))
}

/// 配置里的默认模型：配置文件里的 `model` 选择优先，其次启动配置。
fn requested_default(config: &KernelConfig, info: &ConfigInfo) -> Option<ModelRef> {
    info.model
        .clone()
        .map(ModelRef::from)
        .or_else(|| config.default_model.clone())
}

/// 命令回复的接收端可能已经离开，此时忽略发送失败即可。
fn respond<T>(reply: crate::command::Reply<T>, result: Result<T, KernelError>) {
    let _ = reply.send(result);
}

/// 内置命令渲染：模板含 `$ARGUMENTS` 时替换，否则把输入附在末尾。
fn render_builtin(template: &str, input: &str, workspace: &str) -> String {
    let template = template.replace("${path}", workspace);
    let value = input.trim();
    if template.contains("$ARGUMENTS") {
        return template.replace("$ARGUMENTS", value);
    }
    if value.is_empty() {
        return template;
    }
    if template.is_empty() {
        return value.to_owned();
    }
    format!("{template}\n\n{value}")
}

/// 配置命令的模板求值：支持 `$ARGUMENTS` 与 `$1..$N` 占位符。
fn evaluate_template(template: &str, input: &str) -> String {
    let args = parse_command_args(input);
    let last = max_placeholder(template);
    let mut out = String::with_capacity(template.len());
    let bytes = template.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'$' {
            if template[index..].starts_with("$ARGUMENTS") {
                out.push_str(input);
                index += "$ARGUMENTS".len();
                continue;
            }
            let start = index + 1;
            let mut end = start;
            while end < bytes.len() && bytes[end].is_ascii_digit() {
                end += 1;
            }
            if let Some(number) = parse_placeholder(&bytes[start..end]) {
                let arg_index = number - 1;
                if arg_index < args.len() {
                    if number == last {
                        out.push_str(&args[arg_index..].join(" "));
                    } else {
                        out.push_str(&args[arg_index]);
                    }
                }
                index = end;
                continue;
            }
        }
        let ch = template[index..].chars().next().unwrap_or_default();
        out.push(ch);
        index += ch.len_utf8();
    }
    if last == 0 && !template.contains("$ARGUMENTS") && !input.trim().is_empty() {
        out.push_str("\n\n");
        out.push_str(input);
    }
    out.trim().to_owned()
}

/// 命令参数解析与 TS 正则 `/(?:\[Image\s+\d+\]|"[^"]*"|'[^']*'|[^\s"']+)/gi`
/// 保持一致；引号只包裹参数，不进入参数值。
fn parse_command_args(input: &str) -> Vec<String> {
    let chars: Vec<char> = input.chars().collect();
    let mut args = Vec::new();
    let mut index = 0;
    while index < chars.len() {
        if let Some(end) = image_arg_end(&chars, index) {
            let value: String = chars[index..end].iter().collect();
            args.push(value);
            index = end;
            continue;
        }
        let ch = chars[index];
        if ch == '"' || ch == '\'' {
            let close = chars[index + 1..]
                .iter()
                .position(|item| *item == ch)
                .map(|offset| index + 1 + offset);
            if let Some(close) = close {
                let value: String = chars[index + 1..close].iter().collect();
                args.push(value);
                index = close + 1;
            } else {
                index += 1;
            }
            continue;
        }
        if ch.is_whitespace() {
            index += 1;
            continue;
        }
        let start = index;
        index += 1;
        while index < chars.len()
            && !chars[index].is_whitespace()
            && chars[index] != '"'
            && chars[index] != '\''
        {
            index += 1;
        }
        let value: String = chars[start..index].iter().collect();
        args.push(value);
    }
    args
}

/// 匹配 `[Image <digits>]`（`Image` 不区分大小写），返回结束位置。
fn image_arg_end(chars: &[char], start: usize) -> Option<usize> {
    if chars.get(start) != Some(&'[') {
        return None;
    }
    let mut index = start + 1;
    for expected in "image".chars() {
        let ch = *chars.get(index)?;
        if !ch.eq_ignore_ascii_case(&expected) {
            return None;
        }
        index += 1;
    }
    if !chars.get(index).is_some_and(|ch| ch.is_whitespace()) {
        return None;
    }
    while chars.get(index).is_some_and(|ch| ch.is_whitespace()) {
        index += 1;
    }
    let digits = index;
    while chars.get(index).is_some_and(|ch| ch.is_ascii_digit()) {
        index += 1;
    }
    if index == digits || chars.get(index) != Some(&']') {
        return None;
    }
    Some(index + 1)
}

fn max_placeholder(template: &str) -> usize {
    let bytes = template.as_bytes();
    let mut max = 0;
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] != b'$' {
            index += 1;
            continue;
        }
        let start = index + 1;
        let mut end = start;
        while end < bytes.len() && bytes[end].is_ascii_digit() {
            end += 1;
        }
        if let Some(number) = parse_placeholder(&bytes[start..end]) {
            max = max.max(number);
            index = end;
            continue;
        }
        index += 1;
    }
    max
}

/// 占位符编号与 TS 正则 `[1-9]\d*` 一致：不允许前导零。
fn parse_placeholder(digits: &[u8]) -> Option<usize> {
    if digits.first().is_none_or(|first| *first == b'0') {
        return None;
    }
    std::str::from_utf8(digits).ok()?.parse().ok()
}

fn decode_diffs(data: &str) -> Result<Vec<FileDiffInfo>, KernelError> {
    serde_json::from_str(data)
        .map_err(|error| KernelError::Storage(format!("failed to decode turn diff: {error}")))
}

fn record_queue_delivered(
    store: &dyn SessionStore,
    bus: &EventBus,
    session_id: &SessionId,
    queue_id: &MessageId,
) -> Result<(), KernelError> {
    queue::delivered(store, bus, session_id, queue_id)
}

/// 占用会话压缩槽并串行消费队列里的压缩请求。
async fn run_compaction(
    deps: CompactionDeps,
    turns: Arc<TurnBoard>,
    store: Arc<dyn SessionStore>,
    bus: EventBus,
    session_id: SessionId,
) {
    let _guard = turns.acquire_compaction(&session_id).await;
    loop {
        let pending = match queue::list(store.as_ref(), &session_id) {
            Ok(items) => items
                .into_iter()
                .find(|info| matches!(&info.item, QueueItem::Compaction { .. })),
            Err(_) => break,
        };
        let Some(info) = pending else {
            break;
        };
        match store.queue_remove(&info.id) {
            Ok(true) => {
                let _ = record_queue_delivered(store.as_ref(), &bus, &session_id, &info.id);
                let _ =
                    compaction::compact(deps.clone(), &session_id, CompactionReason::Manual).await;
            }
            Ok(false) => continue,
            Err(_) => break,
        }
    }
}

impl Runtime {
    async fn run(mut self, mut commands: mpsc::UnboundedReceiver<Command>) {
        let turns = self.turns.clone();
        loop {
            tokio::select! {
                command = commands.recv() => match command {
                    Some(command) => self.handle(command),
                    None => break,
                },
                _ = turns.finished_notify.notified() => {}
            }
            self.pump_queue();
        }
        self.turns.cancel_all();
    }

    /// 回合结束后把队列里的 steer 用户消息投递成下一回合。
    fn pump_queue(&self) {
        for session_id in self.turns.take_finished() {
            let _ = self.advance_queue(&session_id);
        }
    }

    fn advance_queue(&self, session_id: &SessionId) -> Result<(), KernelError> {
        if self.turns.is_busy(session_id) {
            return Ok(());
        }
        let session = self.load_session(session_id)?;
        if session.archived {
            return Ok(());
        }
        let pending = queue::list(self.store.as_ref(), session_id)?;
        let Some(info) = pending.into_iter().find(|info| {
            matches!(
                &info.item,
                QueueItem::User {
                    delivery: QueueDelivery::Steer,
                    ..
                }
            )
        }) else {
            return Ok(());
        };
        let QueueItem::User { payload, .. } = info.item else {
            return Ok(());
        };
        match self.start_turn(
            session,
            info.id.clone(),
            payload.text,
            payload.files.unwrap_or_default(),
            None,
            None,
        ) {
            Ok(()) => {
                if self.store.queue_remove(&info.id)? {
                    record_queue_delivered(self.store.as_ref(), &self.bus, session_id, &info.id)?;
                }
                Ok(())
            }
            Err(KernelError::TurnInProgress(_)) => Ok(()),
            Err(error) => {
                let _ = queue::cancel(self.store.as_ref(), &self.bus, session_id, &info.id);
                Err(error)
            }
        }
    }

    fn handle(&mut self, command: Command) {
        match command {
            Command::CreateSession { request, reply } => {
                respond(reply, self.create_session(request));
            }
            Command::ListSessions { reply } => {
                respond(reply, self.store.list());
            }
            Command::GetSession { session_id, reply } => {
                respond(reply, self.get_session(&session_id));
            }
            Command::UpdateSession {
                session_id,
                update,
                reply,
            } => {
                respond(reply, self.update_session(&session_id, update));
            }
            Command::SwitchAgent {
                session_id,
                request,
                reply,
            } => {
                respond(reply, self.switch_agent(&session_id, request));
            }
            Command::SwitchModel {
                session_id,
                request,
                reply,
            } => {
                respond(reply, self.switch_model(&session_id, request));
            }
            Command::SessionContext { session_id, reply } => {
                respond(reply, self.session_context(&session_id));
            }
            Command::SessionLog {
                session_id,
                after,
                reply,
            } => {
                respond(reply, self.session_log(&session_id, after));
            }
            Command::SessionDiff {
                session_id,
                from,
                to,
                reply,
            } => {
                respond(reply, self.session_diff(&session_id, from, to));
            }
            Command::SessionMessages {
                session_id,
                query,
                reply,
            } => {
                respond(reply, self.session_messages(&session_id, &query));
            }
            Command::SubmitPrompt {
                session_id,
                request,
                reply,
            } => {
                respond(reply, self.submit_prompt(&session_id, request));
            }
            Command::CancelTurn { session_id, reply } => {
                respond(reply, self.cancel_turn(&session_id));
            }
            Command::CompactSession {
                session_id,
                request,
                reply,
            } => {
                respond(reply, self.compact_session(&session_id, request));
            }
            Command::ListQueue { session_id, reply } => {
                let result = self
                    .load_session(&session_id)
                    .and_then(|_| queue::list(self.store.as_ref(), &session_id));
                respond(reply, result);
            }
            Command::CancelQueue {
                session_id,
                queue_id,
                reply,
            } => {
                let result = self.load_session(&session_id).and_then(|_| {
                    queue::cancel(self.store.as_ref(), &self.bus, &session_id, &queue_id)
                });
                respond(reply, result);
            }
            Command::UpdateQueue {
                session_id,
                queue_id,
                delivery,
                reply,
            } => {
                respond(reply, self.update_queue(&session_id, &queue_id, delivery));
            }
            Command::ListForms { session_id, reply } => {
                respond(reply, Ok(self.forms.list(session_id.as_ref())));
            }
            Command::GetForm {
                session_id,
                form_id,
                reply,
            } => {
                respond(reply, self.forms.detail(&session_id, &form_id));
            }
            Command::CreateForm {
                session_id,
                request,
                reply,
            } => {
                respond(reply, self.forms.create(session_id, request));
            }
            Command::ReplyForm {
                session_id,
                form_id,
                answer,
                reply,
            } => {
                respond(reply, self.forms.reply(&session_id, &form_id, answer));
            }
            Command::CancelForm {
                session_id,
                form_id,
                message,
                reply,
            } => {
                respond(reply, self.forms.cancel(&session_id, &form_id, message));
            }
            Command::RunCommand {
                session_id,
                request,
                reply,
            } => {
                respond(reply, self.run_command(&session_id, request));
            }
            Command::ListAgents { reply } => {
                let agents = agent::list(&self.info, self.home.as_deref());
                respond(reply, Ok(agents));
            }
            Command::GetAgent { agent_id, reply } => {
                match agent::get(&self.info, self.home.as_deref(), &agent_id) {
                    Some(agent) => respond(reply, Ok(agent)),
                    None => {
                        let error = KernelError::AgentNotFound(agent_id);
                        respond(reply, Err(error));
                    }
                }
            }
            Command::ListCommands { reply } => {
                respond(reply, Ok(self.list_commands()));
            }
            Command::ListPermissionRequests { reply } => {
                respond(reply, Ok(self.permissions.list()));
            }
            Command::ListSessionPermissions { session_id, reply } => {
                respond(reply, self.list_session_permissions(&session_id));
            }
            Command::GetSessionPermission {
                session_id,
                request_id,
                reply,
            } => {
                respond(reply, self.permissions.get_owned(&session_id, &request_id));
            }
            Command::AskPermission {
                session_id,
                request,
                reply,
            } => {
                respond(reply, self.ask_permission(&session_id, request));
            }
            Command::ResolvePermission {
                session_id,
                request_id,
                decision,
                message,
                reply,
            } => {
                respond(
                    reply,
                    self.resolve_permission(&session_id, &request_id, decision, message),
                );
            }
            Command::ListSavedPermissions { project_id, reply } => {
                respond(reply, self.list_saved_permissions(project_id.as_deref()));
            }
            Command::UpdateSavedPermission { id, update, reply } => {
                respond(reply, self.update_saved_permission(&id, &update));
            }
            Command::RemoveSavedPermission { id, reply } => {
                respond(reply, self.remove_saved_permission(&id));
            }
            Command::GetConfig { reply } => {
                respond(reply, self.config_entries());
            }
            Command::UpdateConfig { patch, reply } => {
                respond(reply, self.update_config(&patch));
            }
            Command::ListShells { reply } => {
                respond(reply, Ok(shell::list()));
            }
            Command::ListProviders { reply } => {
                respond(reply, Ok(self.providers.available()));
            }
            Command::GetProvider { provider_id, reply } => {
                respond(reply, self.get_provider(&provider_id));
            }
            Command::ListProviderModels { input, reply } => {
                tokio::spawn(async move {
                    let client = ai::providers::openai_compatible::Client::without_key()
                        .with_endpoint(input.base_url);
                    let client = match input.api_key.filter(|key| !key.is_empty()) {
                        Some(key) => client.with_credential(ai::Credential::ApiKey(key)),
                        None => client,
                    };
                    let result = client
                        .list_models()
                        .await
                        .map_err(KernelError::provider_models);
                    respond(reply, result);
                });
            }
            Command::ListModels { types, reply } => {
                respond(reply, self.available_models(types.as_deref()));
            }
            Command::DefaultModel { reply } => {
                respond(reply, self.default_model());
            }
            Command::ListCredentials { reply } => {
                respond(reply, self.credentials.list());
            }
            Command::CreateCredential { input, reply } => {
                respond(reply, self.credentials.create(input));
            }
            Command::UpdateCredential { id, update, reply } => {
                respond(reply, self.credentials.update(&id, &update));
            }
            Command::ActivateCredential { id, reply } => {
                respond(reply, self.credentials.activate(&id));
            }
            Command::DeleteCredential { id, reply } => {
                respond(reply, self.credentials.remove(&id));
            }
            Command::ListIntegrations { reply } => {
                respond(reply, self.integrations.list());
            }
            Command::GetIntegration {
                integration_id,
                reply,
            } => {
                respond(reply, self.integrations.get(&integration_id));
            }
            Command::ConnectIntegrationKey {
                integration_id,
                input,
                reply,
            } => {
                respond(reply, self.integrations.connect_key(&integration_id, input));
            }
            Command::ConnectIntegrationExternal {
                integration_id,
                input,
                reply,
            } => {
                respond(
                    reply,
                    self.integrations.connect_external(&integration_id, input),
                );
            }
            Command::ConnectIntegrationOAuth {
                integration_id,
                input,
                reply,
            } => {
                respond(
                    reply,
                    self.integrations.connect_oauth(&integration_id, input),
                );
            }
            Command::OAuthAttemptStatus {
                integration_id,
                attempt_id,
                reply,
            } => {
                respond(
                    reply,
                    self.integrations.oauth_status(&integration_id, &attempt_id),
                );
            }
            Command::CompleteOAuthAttempt {
                integration_id,
                attempt_id,
                input,
                reply,
            } => {
                respond(
                    reply,
                    self.integrations
                        .oauth_complete(&integration_id, &attempt_id, input),
                );
            }
            Command::CancelOAuthAttempt {
                integration_id,
                attempt_id,
                reply,
            } => {
                respond(
                    reply,
                    self.integrations.oauth_cancel(&integration_id, &attempt_id),
                );
            }
            Command::ConnectIntegrationCommand {
                integration_id,
                input,
                reply,
            } => {
                respond(
                    reply,
                    self.integrations.connect_command(&integration_id, input),
                );
            }
            Command::CommandAttemptStatus {
                integration_id,
                attempt_id,
                reply,
            } => {
                respond(
                    reply,
                    self.integrations
                        .command_status(&integration_id, &attempt_id),
                );
            }
            Command::CancelCommandAttempt {
                integration_id,
                attempt_id,
                reply,
            } => {
                respond(
                    reply,
                    self.integrations
                        .command_cancel(&integration_id, &attempt_id),
                );
            }
            Command::AddIntegrationWellKnown { url, reply } => {
                respond(reply, self.integrations.add_wellknown(&url));
            }
            Command::ListPlugins { reply } => {
                respond(reply, self.plugin.list());
            }
            Command::GetPluginGui { id, reply } => {
                respond(reply, self.plugin.gui(&id));
            }
            Command::CheckPlugins { request, reply } => {
                respond(reply, self.plugin.check(request));
            }
            Command::UpdatePlugins { targets, reply } => {
                respond(reply, self.plugin.update(targets));
            }
            Command::LocalPlugins { reply } => {
                respond(reply, self.plugin.local_plugins());
            }
            Command::CatalogPlugins { reply } => {
                let plugin = self.plugin.clone();
                tokio::spawn(async move {
                    respond(reply, plugin.catalog().await);
                });
            }
            Command::PluginReadme { id, version, reply } => {
                let plugin = self.plugin.clone();
                tokio::spawn(async move {
                    let result = plugin.readme(&id, version.as_deref()).await;
                    respond(reply, result);
                });
            }
            Command::InstallPlugin { request, reply } => {
                let plugin = self.plugin.clone();
                tokio::spawn(async move {
                    respond(reply, plugin.install(request).await);
                });
            }
            Command::UninstallPlugin { id, reply } => {
                respond(reply, self.plugin.uninstall(&id));
            }
            Command::ReloadPlugin { id, reply } => {
                respond(reply, self.plugin.reload(&id));
            }
            Command::RuntimeRetry { id, reply } => {
                respond(reply, self.plugin.runtime_retry(&id));
            }
            Command::PluginInboxList { reply } => {
                respond(reply, self.plugin.inbox_list());
            }
            Command::PluginInboxPublish { payload, reply } => {
                respond(reply, self.plugin.inbox_publish(payload));
            }
            Command::PluginInboxMark { id, reply } => {
                respond(reply, self.plugin.inbox_mark(&id));
            }
            Command::PluginInboxDelete { id, reply } => {
                respond(reply, self.plugin.inbox_delete(&id));
            }
        }
    }

    fn config_entries(&self) -> Result<Vec<ConfigEntry>, KernelError> {
        self.config_service.entries()
    }

    fn update_config(&mut self, patch: &ConfigPatch) -> Result<bool, KernelError> {
        let changed = self.config_service.update(patch)?;
        if !changed {
            return Ok(false);
        }
        let info = self.config_service.snapshot()?;
        self.providers = ProviderCatalog::build(&self.config, &info);
        self.models = ModelCatalog::build(&self.providers, requested_default(&self.config, &info));
        self.integrations.replace(&self.config, &info);
        self.info = info;
        self.bus.publish(Event::ConfigUpdated {});
        self.bus.publish(Event::ProviderUpdated {});
        self.bus.publish(Event::ModelUpdated {});
        self.bus.publish(Event::IntegrationUpdated {});
        Ok(true)
    }

    /// 已连接的提供商：集成有凭据或环境变量连接，或在配置里显式声明启用。
    fn connected_providers(&self) -> Result<BTreeSet<ProviderId>, KernelError> {
        let connected: BTreeSet<String> = self
            .integrations
            .list()?
            .into_iter()
            .filter(|integration| !integration.connections.is_empty())
            .map(|integration| integration.id)
            .collect();
        let records = self.providers.records.values().filter(|record| {
            let integration_id = record
                .info
                .integration_id
                .as_deref()
                .unwrap_or(record.info.id.as_str());
            record.info.activation == ProviderActivation::Enabled
                || connected.contains(integration_id)
        });
        Ok(records.map(|record| record.info.id.clone()).collect())
    }

    /// `/api/model`：只返回已连接提供商支持的模型。
    fn available_models(&self, types: Option<&[String]>) -> Result<Vec<ModelInfo>, KernelError> {
        let providers = self.connected_providers()?;
        Ok(self.models.available_in(types, &providers))
    }

    /// `/api/model/default`：默认模型同样限制在已连接提供商内。
    fn default_model(&self) -> Result<Option<ModelInfo>, KernelError> {
        let providers = self.connected_providers()?;
        Ok(self.models.default_in(&providers).cloned())
    }

    fn get_provider(&self, provider_id: &ProviderId) -> Result<ProviderInfo, KernelError> {
        self.providers
            .get(provider_id)
            .ok_or_else(|| KernelError::ProviderNotFound(provider_id.clone()))
    }

    fn load_session(&self, session_id: &SessionId) -> Result<Session, KernelError> {
        self.store
            .load(session_id)?
            .ok_or_else(|| KernelError::SessionNotFound(session_id.clone()))
    }

    fn title_deps(&self) -> TitleDeps {
        TitleDeps {
            info: self.info.clone(),
            store: self.store.clone(),
            bus: self.bus.clone(),
            providers: self.providers.clone(),
            models: self.models.clone(),
            credentials: self.credentials.clone(),
            home: self.home.clone(),
        }
    }

    fn compaction_deps(&self) -> CompactionDeps {
        CompactionDeps {
            info: self.info.clone(),
            store: self.store.clone(),
            bus: self.bus.clone(),
            providers: self.providers.clone(),
            models: self.models.clone(),
            credentials: self.credentials.clone(),
            home: self.home.clone(),
        }
    }

    fn create_session(&self, request: SessionCreateRequest) -> Result<SessionInfo, KernelError> {
        let id = request.id.unwrap_or_else(ids::session_id);
        if let Some(existing) = self.store.load(&id)? {
            return Ok(existing.info);
        }
        let mut session = Session::new(id, request.title);
        if let Some(agent_id) = request.agent {
            let found = agent::get(&self.info, self.home.as_deref(), &agent_id)
                .ok_or_else(|| KernelError::AgentNotFound(agent_id.clone()))?;
            session.agent = Some(found.id);
        }
        session.model = request.model;
        session.prompt = request.prompt;
        session.metadata = request.metadata;
        session.permissions = request.permissions;
        self.store.save(&session)?;
        self.bus.publish(Event::SessionCreated {
            session: session.info.clone(),
        });
        Ok(session.info)
    }

    fn get_session(&self, session_id: &SessionId) -> Result<SessionSnapshot, KernelError> {
        let session = self
            .store
            .load_info(session_id)?
            .ok_or_else(|| KernelError::SessionNotFound(session_id.clone()))?;
        let query = SessionMessagesQuery {
            limit: Some(SNAPSHOT_MESSAGE_LIMIT),
            order: Some(MessageOrder::Desc),
            ..Default::default()
        };
        let page = self
            .store
            .message_page(session_id, &query)?
            .unwrap_or_default();
        let has_older = page.data.len() as u32 == SNAPSHOT_MESSAGE_LIMIT;
        let cursor = has_older
            .then_some(page.cursor.next)
            .flatten()
            .map(|previous| MessageCursor {
                previous: Some(previous),
                next: None,
            });
        let mut messages = page.data;
        messages.reverse();
        Ok(SessionSnapshot {
            session,
            messages,
            cursor,
        })
    }

    fn update_session(
        &self,
        session_id: &SessionId,
        update: SessionUpdateRequest,
    ) -> Result<(), KernelError> {
        let mut session = self.load_session(session_id)?;
        if let Some(title) = update.title {
            session.info.title = Some(title);
        }
        if let Some(metadata) = update.metadata {
            session.metadata = Some(metadata);
        }
        if let Some(permissions) = update.permissions {
            session.permissions = Some(permissions);
        }
        if let Some(prompt) = update.prompt {
            session.prompt = Some(prompt);
        }
        if let Some(archived) = update.archived {
            session.archived = archived;
            session.info.archived = archived;
            if archived {
                self.cancel_turn(session_id)?;
            }
        }
        if let Some(pinned) = update.pinned {
            session.pinned = pinned;
        }
        session.info.updated_at = now_millis();
        self.store.save_meta(&session)?;
        self.bus.publish(Event::SessionCreated {
            session: session.info,
        });
        Ok(())
    }

    fn switch_agent(
        &self,
        session_id: &SessionId,
        request: SessionAgentRequest,
    ) -> Result<(), KernelError> {
        let mut session = self.load_session(session_id)?;
        if agent::get(&self.info, self.home.as_deref(), &request.agent).is_none() {
            return Err(KernelError::AgentNotFound(request.agent));
        }
        session.agent = Some(request.agent);
        session.info.updated_at = now_millis();
        self.store.save_meta(&session)?;
        self.bus.publish(Event::SessionCreated {
            session: session.info,
        });
        Ok(())
    }

    fn switch_model(
        &self,
        session_id: &SessionId,
        request: SessionModelRequest,
    ) -> Result<(), KernelError> {
        let mut session = self.load_session(session_id)?;
        let model = self
            .models
            .get(&request.model.provider, &request.model.model)
            .cloned()
            .ok_or_else(|| {
                KernelError::ModelNotFound(
                    request.model.provider.clone(),
                    request.model.model.clone(),
                )
            })?;
        with_variant(model, request.model.variant.as_deref())?;
        session.model = Some(request.model);
        session.info.updated_at = now_millis();
        self.store.save_meta(&session)?;
        self.bus.publish(Event::SessionCreated {
            session: session.info,
        });
        Ok(())
    }

    fn session_context(&self, session_id: &SessionId) -> Result<Vec<Message>, KernelError> {
        Ok(self.load_session(session_id)?.context_messages())
    }

    fn session_log(
        &self,
        session_id: &SessionId,
        after: i64,
    ) -> Result<Vec<SessionLogEntry>, KernelError> {
        self.load_session(session_id)?;
        let entries = self
            .store
            .load_events(session_id.as_str(), after)?
            .into_iter()
            .map(|stored| {
                let data = serde_json::from_str(&stored.data).unwrap_or(Value::Null);
                crate::bus::log_entry(stored, data)
            })
            .collect();
        Ok(entries)
    }

    fn session_diff(
        &self,
        session_id: &SessionId,
        from: Option<MessageId>,
        to: Option<MessageId>,
    ) -> Result<Vec<FileDiffInfo>, KernelError> {
        self.load_session(session_id)?;
        if let Some(from) = from {
            let Some(diff) = self.store.get_turn_diff(session_id, &from)? else {
                return Ok(Vec::new());
            };
            return decode_diffs(&diff.data);
        }
        let diffs = self.store.turn_diffs(session_id)?;
        let range = match &to {
            Some(to) => diffs
                .iter()
                .position(|diff| diff.from_message_id.as_str() == to.as_str())
                .map_or(diffs.len(), |index| index + 1),
            None => diffs.len(),
        };
        let mut merged: BTreeMap<String, FileDiffInfo> = BTreeMap::new();
        for diff in &diffs[..range] {
            for file in decode_diffs(&diff.data)? {
                merged.insert(file.file.clone(), file);
            }
        }
        Ok(merged.into_values().collect())
    }

    fn submit_prompt(
        &self,
        session_id: &SessionId,
        request: SessionPromptRequest,
    ) -> Result<(), KernelError> {
        let session = self.load_session(session_id)?;
        if session.archived {
            return Err(KernelError::SessionArchived(session_id.clone()));
        }
        let delivery = request.delivery.unwrap_or(QueueDelivery::Steer);
        let item = QueueItem::User {
            payload: UserPayload {
                text: request.text,
                files: request.files,
                agents: request.agents,
                skills: request.skills,
                metadata: request.metadata,
            },
            delivery,
        };
        let QueueInfo { id, item, .. } =
            queue::enqueue(self.store.as_ref(), &self.bus, session_id, item)?;
        if delivery != QueueDelivery::Steer || self.turns.is_busy(session_id) {
            return Ok(());
        }
        let QueueItem::User { payload, .. } = item else {
            return Ok(());
        };
        match self.start_turn(
            session,
            id.clone(),
            payload.text,
            payload.files.unwrap_or_default(),
            None,
            None,
        ) {
            Ok(()) => {
                if self.store.queue_remove(&id)? {
                    record_queue_delivered(self.store.as_ref(), &self.bus, session_id, &id)?;
                }
                Ok(())
            }
            Err(KernelError::TurnInProgress(_)) => Ok(()),
            Err(error) => {
                let _ = queue::cancel(self.store.as_ref(), &self.bus, session_id, &id);
                Err(error)
            }
        }
    }

    fn compact_session(
        &self,
        session_id: &SessionId,
        request: SessionCompactionRequest,
    ) -> Result<QueueInfo, KernelError> {
        let session = self.load_session(session_id)?;
        if session.archived {
            return Err(KernelError::SessionArchived(session_id.clone()));
        }
        let delivery = request.delivery.unwrap_or(QueueDelivery::Steer);
        let info = queue::enqueue(
            self.store.as_ref(),
            &self.bus,
            session_id,
            QueueItem::Compaction {
                payload: CompactionPayload::default(),
                delivery,
            },
        )?;
        tokio::spawn(run_compaction(
            self.compaction_deps(),
            self.turns.clone(),
            self.store.clone(),
            self.bus.clone(),
            session_id.clone(),
        ));
        Ok(info)
    }

    fn update_queue(
        &self,
        session_id: &SessionId,
        queue_id: &MessageId,
        delivery: QueueDelivery,
    ) -> Result<(), KernelError> {
        let session = self.load_session(session_id)?;
        if delivery == QueueDelivery::Steer && session.archived {
            return Err(KernelError::SessionArchived(session_id.clone()));
        }
        queue::update_delivery(
            self.store.as_ref(),
            &self.bus,
            session_id,
            queue_id,
            delivery,
        )?;
        if delivery == QueueDelivery::Steer && !self.turns.is_busy(session_id) {
            self.advance_queue(session_id)?;
        }
        Ok(())
    }

    fn run_command(
        &self,
        session_id: &SessionId,
        request: CommandRequest,
    ) -> Result<(), KernelError> {
        let session = self.load_session(session_id)?;
        if session.archived {
            return Err(KernelError::SessionArchived(session_id.clone()));
        }
        let workspace = self
            .executor
            .workspace()
            .map(|path| path.to_string_lossy().into_owned())
            .unwrap_or_else(|| ".".to_owned());
        let configured = self
            .info
            .commands
            .as_ref()
            .and_then(|commands| commands.get(&request.name));
        let (text, agent_override, model_override) = if let Some(command) = configured {
            let (agent_override, agent_model) = match &command.agent {
                Some(agent_id) => {
                    let agent = agent::get(&self.info, self.home.as_deref(), agent_id)
                        .ok_or_else(|| KernelError::AgentNotFound(agent_id.clone()))?;
                    (Some(agent_id.clone()), agent.model)
                }
                None => (None, None),
            };
            let model_override = command.model.clone().or(agent_model).map(ModelRef::from);
            let text = evaluate_template(&command.template, &request.text);
            (text, agent_override, model_override)
        } else if request.name == "init" {
            (
                render_builtin(INIT_TEMPLATE, &request.text, &workspace),
                None,
                None,
            )
        } else if request.name == "review" {
            (
                render_builtin(REVIEW_TEMPLATE, &request.text, &workspace),
                None,
                None,
            )
        } else {
            return Err(KernelError::CommandNotFound(request.name.clone()));
        };
        let delivery = request.delivery.unwrap_or(QueueDelivery::Steer);
        if delivery == QueueDelivery::Steer && !self.turns.is_busy(session_id) {
            let message_id = ids::message_id();
            match self.start_turn(
                session,
                message_id,
                text.clone(),
                request.files.clone().unwrap_or_default(),
                agent_override,
                model_override,
            ) {
                Ok(()) => return Ok(()),
                Err(KernelError::TurnInProgress(_)) => {}
                Err(error) => return Err(error),
            }
        }
        queue::enqueue(
            self.store.as_ref(),
            &self.bus,
            session_id,
            QueueItem::User {
                payload: UserPayload {
                    text,
                    files: request.files,
                    agents: request.agents,
                    skills: request.skills,
                    metadata: None,
                },
                delivery,
            },
        )?;
        Ok(())
    }

    fn list_commands(&self) -> Vec<CommandInfo> {
        let mut commands = BTreeMap::new();
        commands.insert(
            "init".to_owned(),
            CommandInfo {
                name: "init".to_owned(),
                description: Some(INIT_DESCRIPTION.to_owned()),
            },
        );
        commands.insert(
            "review".to_owned(),
            CommandInfo {
                name: "review".to_owned(),
                description: Some(REVIEW_DESCRIPTION.to_owned()),
            },
        );
        if let Some(configured) = &self.info.commands {
            for (name, command) in configured {
                commands.insert(
                    name.clone(),
                    CommandInfo {
                        name: name.clone(),
                        description: command.description.clone(),
                    },
                );
            }
        }
        commands.into_values().collect()
    }

    fn start_turn(
        &self,
        mut session: Session,
        user_message_id: MessageId,
        text: String,
        files: Vec<Value>,
        agent_override: Option<String>,
        model_override: Option<ModelRef>,
    ) -> Result<(), KernelError> {
        let session_id = session.info.id.clone();
        let requested_agent = agent_override.as_deref().or(session.agent.as_deref());
        let Some(agent) = agent::resolve(&self.info, self.home.as_deref(), requested_agent) else {
            let missing = requested_agent.unwrap_or(agent::DEFAULT_AGENT);
            return Err(KernelError::AgentNotFound(missing.to_owned()));
        };
        if agent_override.is_some() {
            // 命令级代理覆盖只作用于本回合，不写回会话元数据。
            session.agent = Some(agent.id.clone());
        }
        let requested_model = model_override
            .or_else(|| session.model.clone())
            .or_else(|| agent.model.clone().map(ModelRef::from));
        let resolver = ModelResolver::new(&self.models, &self.providers, &self.credentials);
        let resolution = match resolver.resolve(requested_model)? {
            Some(resolution) => resolution,
            None => resolver
                .resolve(None)?
                .ok_or(KernelError::ModelNotConfigured)?,
        };
        let turn_id = ids::turn_id();
        let (cancel_tx, cancel_rx) = watch::channel(false);
        self.turns
            .insert(session_id.clone(), turn_id.clone(), cancel_tx)?;
        let guard = TurnGuard {
            turns: self.turns.clone(),
            session_id,
            turn_id,
        };
        let run = Run {
            session,
            user_message_id,
            text,
            files,
            config: self.config.clone(),
            info: self.info.clone(),
            agent,
            resolution,
            store: self.store.clone(),
            bus: self.bus.clone(),
            permissions: self.permissions.clone(),
            forms: self.forms.clone(),
            tools: self.tools.clone(),
            executor: self.executor.clone(),
            cancel: cancel_rx,
            title: Some(self.title_deps()),
            compaction: self.compaction_deps(),
            changes: Vec::new(),
            interrupted_by_tool: false,
        };
        tokio::spawn(async move {
            let _guard = guard;
            runner::execute(run).await;
        });
        Ok(())
    }

    fn cancel_turn(&self, session_id: &SessionId) -> Result<(), KernelError> {
        if let Some(cancel) = self.turns.cancel(session_id) {
            let _ = cancel.send(true);
        }
        Ok(())
    }

    fn session_messages(
        &self,
        session_id: &SessionId,
        query: &SessionMessagesQuery,
    ) -> Result<SessionMessagesResponse, KernelError> {
        self.store
            .message_page(session_id, query)?
            .ok_or_else(|| KernelError::SessionNotFound(session_id.clone()))
    }

    fn list_session_permissions(
        &self,
        session_id: &SessionId,
    ) -> Result<Vec<PermissionRequest>, KernelError> {
        self.load_session(session_id)?;
        Ok(self.permissions.for_session(session_id))
    }

    fn ask_permission(
        &self,
        session_id: &SessionId,
        request: PermissionAskRequest,
    ) -> Result<PermissionAskResponse, KernelError> {
        let session = self.load_session(session_id)?;
        let agent_id = request.agent.as_deref().or(session.agent.as_deref());
        let agent_permissions = self.agent_permissions(agent_id);
        let saved = permission::saved_rules(self.store.as_ref())?;
        let access = permission::ToolAccess {
            action: request.action.clone(),
            resources: request.resources.clone(),
        };
        let effect = permission::evaluate(
            &agent_permissions,
            session.permissions.as_deref(),
            &saved,
            &access,
        );
        let id = request.id.unwrap_or_else(ids::permission_id);
        if effect == PermissionEffect::Ask {
            let pending = PermissionRequest {
                id: id.clone(),
                session_id: session_id.clone(),
                action: request.action,
                resources: request.resources,
                save: request.save,
                metadata: request.metadata,
                source: request.source,
                message: None,
            };
            self.permissions.register(pending.clone(), request.agent)?;
            self.bus
                .publish(Event::PermissionRequested { request: pending });
        }
        Ok(PermissionAskResponse { id, effect })
    }

    /// 答复权限请求；`reject` 由 broker 级联同会话其余挂起请求，
    /// `always` 且请求带有 `save` 时先写入允许规则并自动放行已覆盖的请求。
    fn resolve_permission(
        &self,
        session_id: &SessionId,
        request_id: &PermissionId,
        decision: PermissionReply,
        message: Option<String>,
    ) -> Result<(), KernelError> {
        let request = self.permissions.get_owned(session_id, request_id)?;
        let save = (decision == PermissionReply::Always)
            .then_some(request.save.as_deref())
            .flatten()
            .filter(|resources| !resources.is_empty());
        if let Some(resources) = save {
            self.store
                .permission_saved_add(BASELINE_PROJECT_ID, &request.action, resources)?;
        }
        let resolved = self.permissions.reply(session_id, request_id, decision)?;
        self.notify_resolved(session_id, decision, message.as_deref(), resolved);
        if save.is_some() {
            self.allow_pending(session_id)?;
        }
        Ok(())
    }

    /// 先广播答复事件，再唤醒等待中的工具，保证订阅者先看到决定再看到工具继续执行。
    fn notify_resolved(
        &self,
        session_id: &SessionId,
        decision: PermissionReply,
        message: Option<&str>,
        resolved: Vec<ResolvedPermission>,
    ) {
        for item in resolved {
            self.bus.publish(Event::PermissionResolved {
                session_id: session_id.clone(),
                request_id: item.id,
                reply: decision,
            });
            if let Some(sender) = item.reply {
                let _ = sender.send(PermissionResolution {
                    reply: decision,
                    message: message.map(str::to_owned),
                });
            }
        }
    }

    /// `always` 保存规则后重新评估同会话其余挂起请求，
    /// 已由新规则覆盖的直接按 `always` 答复。
    fn allow_pending(&self, session_id: &SessionId) -> Result<(), KernelError> {
        let session = match self.load_session(session_id) {
            Ok(session) => session,
            Err(KernelError::SessionNotFound(_)) => return Ok(()),
            Err(error) => return Err(error),
        };
        let saved = permission::saved_rules(self.store.as_ref())?;
        for pending in self.permissions.session_requests(session_id) {
            let agent_id = pending.agent.as_deref().or(session.agent.as_deref());
            let agent_permissions = self.agent_permissions(agent_id);
            let access = permission::ToolAccess {
                action: pending.request.action.clone(),
                resources: pending.request.resources.clone(),
            };
            let effect = permission::evaluate(
                &agent_permissions,
                session.permissions.as_deref(),
                &saved,
                &access,
            );
            if effect != PermissionEffect::Allow {
                continue;
            }
            let resolved = match self.permissions.reply(
                session_id,
                &pending.request.id,
                PermissionReply::Always,
            ) {
                Ok(resolved) => resolved,
                Err(KernelError::PermissionNotFound(_)) => continue,
                Err(error) => return Err(error),
            };
            self.notify_resolved(session_id, PermissionReply::Always, None, resolved);
        }
        Ok(())
    }

    fn agent_permissions(&self, agent_id: Option<&str>) -> Vec<PermissionRule> {
        agent::resolve(&self.info, self.home.as_deref(), agent_id)
            .map(|agent| agent.permissions)
            .unwrap_or_default()
    }

    fn list_saved_permissions(
        &self,
        project_id: Option<&str>,
    ) -> Result<Vec<PermissionSavedInfo>, KernelError> {
        let project_id = project_id.unwrap_or(BASELINE_PROJECT_ID);
        let items = self.store.permission_saved_list(Some(project_id))?;
        Ok(items.into_iter().map(permission::saved_info).collect())
    }

    fn update_saved_permission(
        &self,
        id: &str,
        update: &PermissionSavedUpdate,
    ) -> Result<PermissionSavedInfo, KernelError> {
        let item = self.store.permission_saved_update(
            id,
            update.action.as_deref(),
            update.resource.as_deref(),
        )?;
        Ok(permission::saved_info(item))
    }

    fn remove_saved_permission(&self, id: &str) -> Result<(), KernelError> {
        self.store.permission_saved_remove(id)?;
        Ok(())
    }
}
