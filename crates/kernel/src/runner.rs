// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 回合执行：模型流式推理、工具调用、权限门禁、细粒度事件与增量持久化。

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::Arc;

use futures_util::StreamExt;
use protocol::agent::AgentInfo;
use protocol::config::ConfigInfo;
use protocol::diff::FileDiffInfo;
use protocol::error::SessionError;
use protocol::event::{Event, ExecutionInterruptReason};
use protocol::form::{FormCreateRequest, FormState};
use protocol::id::{MessageId, SessionId};
use protocol::message::{ContentPart, Message, Role, ToolCall, ToolResult};
use protocol::model::{FinishReason, ModelSelection, TokenUsage};
use protocol::permission::{PermissionEffect, PermissionReply};
use serde_json::json;
use tokio::sync::watch;

use crate::bus::EventBus;
use crate::clock::now_millis;
use crate::compaction::{self, CompactionDeps, CompactionReason};
use crate::config::KernelConfig;
use crate::error::{KernelError, ProviderFailureKind};
use crate::form::FormBroker;
use crate::ids;
use crate::model::{ModelRequest, ModelStreamEvent, ResolvedModel, RetryDecision, RetryPolicy};
use crate::permission::{PermissionBroker, PermissionResolution};
use crate::session::Session;
use crate::step_title::parse_step_title;
use crate::store::SessionStore;
use crate::title::{self, TitleDeps};
use crate::tool::{ToolCatalog, ToolExecutor};

/// 一个进行中的回合所需的全部依赖。
pub(crate) struct Run {
    pub(crate) session: Session,
    pub(crate) user_message_id: MessageId,
    pub(crate) text: String,
    pub(crate) files: Vec<serde_json::Value>,
    pub(crate) config: KernelConfig,
    pub(crate) info: ConfigInfo,
    pub(crate) agent: AgentInfo,
    pub(crate) resolution: ResolvedModel,
    pub(crate) store: Arc<dyn SessionStore>,
    pub(crate) bus: EventBus,
    pub(crate) permissions: Arc<PermissionBroker>,
    pub(crate) forms: Arc<FormBroker>,
    pub(crate) tools: ToolCatalog,
    pub(crate) executor: Arc<dyn ToolExecutor>,
    pub(crate) cancel: watch::Receiver<bool>,
    pub(crate) title: Option<TitleDeps>,
    pub(crate) compaction: CompactionDeps,
    pub(crate) changes: Vec<FileChange>,
    pub(crate) interrupted_by_tool: bool,
}

/// 本回合内单个文件的修改前后内容，用于生成回合 diff。
pub(crate) struct FileChange {
    pub(crate) file: String,
    pub(crate) before: Option<Vec<u8>>,
    pub(crate) after: Option<Vec<u8>>,
}

impl Run {
    fn record_change(&mut self, file: String, before: Option<Vec<u8>>, after: Option<Vec<u8>>) {
        match self.changes.iter_mut().find(|change| change.file == file) {
            Some(change) => change.after = after,
            None => self.changes.push(FileChange {
                file,
                before,
                after,
            }),
        }
    }
}

enum Outcome {
    Completed,
    Interrupted(ExecutionInterruptReason),
}

/// 执行一个回合，并把成功、失败或中断都落成事件与 durable 日志。
pub(crate) async fn execute(mut run: Run) {
    let session_id = run.session.info.id.clone();
    let result = run_turn(&mut run).await;
    let _ = flush_changes(&mut run, &session_id);
    match result {
        Ok(Outcome::Completed) => {
            let _ = emit(&run, Event::ExecutionSucceeded { session_id });
        }
        Ok(Outcome::Interrupted(reason)) => {
            run.permissions.withdraw_session(&session_id);
            let _ = emit(&run, Event::ExecutionInterrupted { session_id, reason });
        }
        Err(error) => {
            run.permissions.withdraw_session(&session_id);
            let error = session_error(&error);
            let _ = emit(&run, Event::ExecutionFailed { session_id, error });
        }
    }
}

async fn run_turn(run: &mut Run) -> Result<Outcome, KernelError> {
    let session_id = run.session.info.id.clone();
    emit(
        run,
        Event::ExecutionStarted {
            session_id: session_id.clone(),
        },
    )?;
    append_user_message(run)?;
    if let Some(title) = run.title.take() {
        title::spawn(title, run.session.info.id.clone());
    }
    auto_compact(run, &session_id).await?;
    loop {
        if cancelled(run) {
            return Ok(Outcome::Interrupted(ExecutionInterruptReason::User));
        }
        match run_step(run).await? {
            StepOutcome::Interrupted => {
                return Ok(Outcome::Interrupted(ExecutionInterruptReason::User));
            }
            StepOutcome::Completed => return Ok(Outcome::Completed),
            StepOutcome::Continue => {}
        }
    }
}

/// 回合开始前按模型窗口检查上下文；超过阈值时先压缩再重新加载会话。
async fn auto_compact(run: &mut Run, session_id: &SessionId) -> Result<(), KernelError> {
    if !compaction::should_compact(&run.session, &run.resolution.selected, &run.info) {
        return Ok(());
    }
    let deps = run.compaction.clone();
    if !compaction::compact(deps, session_id, CompactionReason::Auto)
        .await
        .unwrap_or(false)
    {
        return Ok(());
    }
    if let Some(session) = run.store.load(session_id)? {
        run.session = session;
    }
    Ok(())
}

enum StepOutcome {
    Completed,
    Continue,
    Interrupted,
}

async fn run_step(run: &mut Run) -> Result<StepOutcome, KernelError> {
    let session_id = run.session.info.id.clone();
    let assistant_message_id = ids::message_id();
    let started = now_millis() as u64;
    let system_chars = system_prompt(run).chars().count() as u64;
    emit(
        run,
        Event::StepStarted {
            session_id: session_id.clone(),
            assistant_message_id: assistant_message_id.clone(),
            agent: run.agent.id.clone(),
            model: model_selection(run),
            started,
        },
    )?;

    let mut model_elapsed = 0u64;
    let (parts, calls, usage, step_title) = loop {
        let request = build_request(run);
        let stream = run.resolution.stream(request);
        let stream_started = now_millis().max(0) as u64;
        let outcome = stream_step(run, &assistant_message_id, stream).await?;
        model_elapsed = model_elapsed
            .saturating_add((now_millis().max(0) as u64).saturating_sub(stream_started));
        match outcome {
            StreamOutcome::Finished {
                parts,
                calls,
                usage,
                step_title,
            } => break (parts, calls, usage, step_title),
            StreamOutcome::Cancelled {
                parts,
                calls,
                step_title,
            } => {
                persist_partial_attempt(run, &assistant_message_id, parts, calls, step_title)?;
                step_interrupted(run, &session_id, &assistant_message_id)?;
                return Ok(StepOutcome::Interrupted);
            }
            StreamOutcome::Retry { decision, error } => {
                schedule_retry(run, &session_id, &assistant_message_id, decision, &error)?;
                if !wait_delay(&run.cancel, decision.delay_ms).await {
                    step_interrupted(run, &session_id, &assistant_message_id)?;
                    return Ok(StepOutcome::Interrupted);
                }
            }
            StreamOutcome::Failed {
                parts,
                calls,
                error,
                step_title,
            } => {
                persist_partial_attempt(run, &assistant_message_id, parts, calls, step_title)?;
                let failure = session_error(&error);
                emit(
                    run,
                    Event::StepFailed {
                        session_id,
                        assistant_message_id,
                        error: failure,
                    },
                )?;
                return Err(error);
            }
        }
    };

    if !parts.is_empty() {
        persist_message(
            run,
            Message {
                id: assistant_message_id.clone(),
                role: Role::Assistant,
                parts,
                created_at: now_millis(),
                metadata: step_metadata(step_title, system_chars, model_selection(run), usage),
            },
        )?;
    }
    let has_calls = !calls.is_empty();
    let finish = if has_calls {
        FinishReason::ToolCalls
    } else {
        FinishReason::Stop
    };
    let mut interrupted = cancelled(run);
    for call in calls {
        if interrupted || cancelled(run) {
            interrupted = true;
            let result = finish_tool(
                run,
                &assistant_message_id,
                &call,
                INTERRUPTED.to_owned(),
                true,
                Some(tool_error("aborted", INTERRUPTED)),
                false,
            )?;
            persist_tool_result(run, result)?;
            continue;
        }
        let result = execute_tool(run, &assistant_message_id, call).await?;
        persist_tool_result(run, result)?;
        if run.interrupted_by_tool || cancelled(run) {
            interrupted = true;
        }
    }
    if interrupted {
        step_interrupted(run, &session_id, &assistant_message_id)?;
        return Ok(StepOutcome::Interrupted);
    }
    let usage = usage.unwrap_or_default();
    record_step_usage(run, usage, model_elapsed)?;
    emit(
        run,
        Event::StepEnded {
            session_id,
            assistant_message_id,
            finish,
            raw_finish: None,
            tokens: usage,
            elapsed_ms: model_elapsed,
        },
    )?;
    if !has_calls {
        return Ok(StepOutcome::Completed);
    }
    Ok(StepOutcome::Continue)
}

const INTERRUPTED: &str = "Tool execution interrupted";

fn persist_partial_attempt(
    run: &mut Run,
    assistant_message_id: &MessageId,
    parts: Vec<ContentPart>,
    calls: Vec<ToolCall>,
    step_title: Option<String>,
) -> Result<(), KernelError> {
    if !parts.is_empty() {
        persist_message(
            run,
            Message {
                id: assistant_message_id.clone(),
                role: Role::Assistant,
                parts,
                created_at: now_millis(),
                metadata: step_title_metadata(step_title),
            },
        )?;
    }
    for call in calls {
        let result = finish_tool(
            run,
            assistant_message_id,
            &call,
            INTERRUPTED.to_owned(),
            true,
            Some(tool_error("aborted", INTERRUPTED)),
            false,
        )?;
        persist_tool_result(run, result)?;
    }
    Ok(())
}

fn step_interrupted(
    run: &Run,
    session_id: &SessionId,
    assistant_message_id: &MessageId,
) -> Result<(), KernelError> {
    emit(
        run,
        Event::StepFailed {
            session_id: session_id.clone(),
            assistant_message_id: assistant_message_id.clone(),
            error: tool_error("aborted", "Step interrupted"),
        },
    )
}

fn model_selection(run: &Run) -> ModelSelection {
    ModelSelection {
        provider_id: run.resolution.selected.provider_id.clone(),
        model: run.resolution.selected.id.clone(),
        variant: run.resolution.variant.clone(),
    }
}

fn schedule_retry(
    run: &Run,
    session_id: &SessionId,
    assistant_message_id: &MessageId,
    decision: RetryDecision,
    error: &KernelError,
) -> Result<(), KernelError> {
    let at = now_millis() as u64 + decision.delay_ms;
    emit(
        run,
        Event::RetryScheduled {
            session_id: session_id.clone(),
            assistant_message_id: assistant_message_id.clone(),
            attempt: decision.attempt,
            at,
            error: session_error(error),
        },
    )
}

enum StreamOutcome {
    Finished {
        parts: Vec<ContentPart>,
        calls: Vec<ToolCall>,
        usage: Option<TokenUsage>,
        step_title: Option<String>,
    },
    Cancelled {
        parts: Vec<ContentPart>,
        calls: Vec<ToolCall>,
        step_title: Option<String>,
    },
    Retry {
        decision: RetryDecision,
        error: KernelError,
    },
    Failed {
        parts: Vec<ContentPart>,
        calls: Vec<ToolCall>,
        error: KernelError,
        step_title: Option<String>,
    },
}

enum Fragment {
    Text {
        ordinal: u32,
        raw: String,
        emitted: usize,
        title: Option<String>,
    },
    Reasoning {
        ordinal: u32,
        text: String,
    },
}

struct StreamState<'a> {
    run: &'a Run,
    assistant_message_id: &'a MessageId,
    next_text: u32,
    next_reasoning: u32,
    fragment: Option<Fragment>,
    parts: Vec<ContentPart>,
    calls: Vec<ToolCall>,
    tool_inputs: HashMap<String, String>,
    usage: Option<TokenUsage>,
    emitted: bool,
    step_title: Option<String>,
}

async fn stream_step(
    run: &Run,
    assistant_message_id: &MessageId,
    mut stream: ai::ProviderStream<'_>,
) -> Result<StreamOutcome, KernelError> {
    let mut state = StreamState {
        run,
        assistant_message_id,
        next_text: 0,
        next_reasoning: 0,
        fragment: None,
        parts: Vec::new(),
        calls: Vec::new(),
        tool_inputs: HashMap::new(),
        usage: None,
        emitted: false,
        step_title: None,
    };
    let mut policy = RetryPolicy::new();
    let mut failure: Option<KernelError> = None;
    let mut cancelled_run = false;
    loop {
        let next = tokio::select! {
            biased;
            _ = wait_cancelled(run.cancel.clone()) => {
                cancelled_run = true;
                break;
            }
            item = stream.next() => item,
        };
        match next {
            Some(Ok(event)) => state.apply(event)?,
            Some(Err(provider_failure)) => {
                if !state.emitted {
                    if let Some(decision) = policy.decide(&provider_failure) {
                        if decision.retry {
                            return Ok(StreamOutcome::Retry {
                                decision,
                                error: KernelError::Provider(provider_failure),
                            });
                        }
                    }
                }
                failure = Some(KernelError::Provider(provider_failure));
                break;
            }
            None => break,
        }
    }
    state.close_fragment()?;
    state.close_tool_inputs()?;
    let step_title = state.step_title.clone();
    if let Some(error) = failure {
        return Ok(StreamOutcome::Failed {
            parts: state.parts,
            calls: state.calls,
            error,
            step_title,
        });
    }
    if cancelled_run {
        return Ok(StreamOutcome::Cancelled {
            parts: state.parts,
            calls: state.calls,
            step_title,
        });
    }
    Ok(StreamOutcome::Finished {
        parts: state.parts,
        calls: state.calls,
        usage: state.usage,
        step_title,
    })
}

impl StreamState<'_> {
    fn apply(&mut self, event: ModelStreamEvent) -> Result<(), KernelError> {
        match event {
            ModelStreamEvent::TextDelta(delta) => {
                self.emitted = true;
                self.push_delta(true, delta)?;
            }
            ModelStreamEvent::ReasoningDelta(delta) => {
                self.emitted = true;
                self.push_delta(false, delta)?;
            }
            ModelStreamEvent::ToolInputStarted { id, name } => {
                self.emitted = true;
                self.close_fragment()?;
                if !self.tool_inputs.contains_key(&id) {
                    self.tool_inputs.insert(id.clone(), String::new());
                    emit(
                        self.run,
                        Event::ToolInputStarted {
                            session_id: self.run.session.info.id.clone(),
                            assistant_message_id: self.assistant_message_id.clone(),
                            id,
                            name,
                        },
                    )?;
                }
            }
            ModelStreamEvent::ToolInputDelta { id, delta } => {
                self.emitted = true;
                self.close_fragment()?;
                self.tool_inputs
                    .entry(id.clone())
                    .or_default()
                    .push_str(&delta);
                publish(
                    self.run,
                    Event::ToolInputDelta {
                        session_id: self.run.session.info.id.clone(),
                        assistant_message_id: self.assistant_message_id.clone(),
                        id,
                        delta,
                    },
                );
            }
            ModelStreamEvent::ToolCall {
                id,
                name,
                arguments,
            } => {
                self.emitted = true;
                self.close_fragment()?;
                self.finish_tool_input(&id, &name, &arguments)?;
            }
            ModelStreamEvent::Finished { usage } => {
                self.usage = usage;
            }
        }
        Ok(())
    }

    fn push_delta(&mut self, text: bool, delta: String) -> Result<(), KernelError> {
        let matching = matches!(
            (&self.fragment, text),
            (Some(Fragment::Text { .. }), true) | (Some(Fragment::Reasoning { .. }), false)
        );
        if !matching {
            self.close_fragment()?;
            self.start_fragment(text)?;
        }
        if text {
            return self.push_text_delta(&delta);
        }
        let (ordinal, buffer) = match &mut self.fragment {
            Some(Fragment::Reasoning { ordinal, text }) => (*ordinal, text),
            _ => unreachable!("reasoning fragment was just started"),
        };
        buffer.push_str(&delta);
        publish(
            self.run,
            Event::ReasoningDelta {
                session_id: self.run.session.info.id.clone(),
                assistant_message_id: self.assistant_message_id.clone(),
                ordinal,
                delta,
            },
        );
        Ok(())
    }

    fn push_text_delta(&mut self, delta: &str) -> Result<(), KernelError> {
        let Some(Fragment::Text {
            ordinal,
            raw,
            emitted,
            title,
        }) = &mut self.fragment
        else {
            unreachable!("text fragment was just started");
        };
        let ordinal = *ordinal;
        raw.push_str(delta);
        let parsed = parse_step_title(raw, true);
        let next_delta = if parsed.text.len() > *emitted {
            let next = parsed.text[*emitted..].to_owned();
            *emitted = parsed.text.len();
            next
        } else {
            String::new()
        };
        let changed_title = match parsed.title {
            Some(next) if title.as_deref() != Some(next.as_str()) => {
                *title = Some(next.clone());
                Some(next)
            }
            _ => None,
        };
        if next_delta.is_empty() && changed_title.is_none() {
            return Ok(());
        }
        publish(
            self.run,
            Event::TextDelta {
                session_id: self.run.session.info.id.clone(),
                assistant_message_id: self.assistant_message_id.clone(),
                ordinal,
                delta: next_delta,
                step_title: changed_title,
            },
        );
        Ok(())
    }

    fn start_fragment(&mut self, text: bool) -> Result<(), KernelError> {
        let session_id = self.run.session.info.id.clone();
        let assistant_message_id = self.assistant_message_id.clone();
        if text {
            let ordinal = self.next_text;
            self.next_text += 1;
            emit(
                self.run,
                Event::TextStarted {
                    session_id,
                    assistant_message_id,
                    ordinal,
                },
            )?;
            self.fragment = Some(Fragment::Text {
                ordinal,
                raw: String::new(),
                emitted: 0,
                title: None,
            });
            return Ok(());
        }
        let ordinal = self.next_reasoning;
        self.next_reasoning += 1;
        emit(
            self.run,
            Event::ReasoningStarted {
                session_id,
                assistant_message_id,
                ordinal,
            },
        )?;
        self.fragment = Some(Fragment::Reasoning {
            ordinal,
            text: String::new(),
        });
        Ok(())
    }

    fn close_fragment(&mut self) -> Result<(), KernelError> {
        let Some(fragment) = self.fragment.take() else {
            return Ok(());
        };
        let session_id = self.run.session.info.id.clone();
        let assistant_message_id = self.assistant_message_id.clone();
        match fragment {
            Fragment::Text {
                ordinal,
                raw,
                title,
                ..
            } => {
                let parsed = parse_step_title(&raw, false);
                let title = parsed.title.or(title);
                if self.step_title.is_none() {
                    self.step_title = title.clone();
                }
                emit(
                    self.run,
                    Event::TextEnded {
                        session_id,
                        assistant_message_id,
                        ordinal,
                        text: parsed.text.clone(),
                        step_title: title,
                    },
                )?;
                self.parts.push(ContentPart::Text { text: parsed.text });
            }
            Fragment::Reasoning { ordinal, text } => {
                emit(
                    self.run,
                    Event::ReasoningEnded {
                        session_id,
                        assistant_message_id,
                        ordinal,
                        text: text.clone(),
                    },
                )?;
                self.parts.push(ContentPart::Reasoning { text });
            }
        }
        Ok(())
    }

    fn finish_tool_input(
        &mut self,
        id: &str,
        name: &str,
        arguments: &serde_json::Value,
    ) -> Result<(), KernelError> {
        let session_id = self.run.session.info.id.clone();
        let assistant_message_id = self.assistant_message_id.clone();
        let raw = match self.tool_inputs.remove(id) {
            Some(raw) => raw,
            None => {
                emit(
                    self.run,
                    Event::ToolInputStarted {
                        session_id: self.run.session.info.id.clone(),
                        assistant_message_id: self.assistant_message_id.clone(),
                        id: id.to_owned(),
                        name: name.to_owned(),
                    },
                )?;
                String::new()
            }
        };
        let text = if raw.is_empty() {
            arguments.to_string()
        } else {
            raw
        };
        emit(
            self.run,
            Event::ToolInputEnded {
                session_id: session_id.clone(),
                assistant_message_id: assistant_message_id.clone(),
                id: id.to_owned(),
                text,
            },
        )?;
        emit(
            self.run,
            Event::ToolCalled {
                session_id,
                assistant_message_id,
                id: id.to_owned(),
                input: arguments.clone(),
                executed: false,
            },
        )?;
        let call = ToolCall {
            id: id.to_owned(),
            name: name.to_owned(),
            arguments: arguments.clone(),
        };
        self.calls.push(call.clone());
        self.parts.push(ContentPart::ToolCall(call));
        Ok(())
    }

    fn close_tool_inputs(&mut self) -> Result<(), KernelError> {
        let mut ids: Vec<String> = self.tool_inputs.keys().cloned().collect();
        ids.sort();
        for id in ids {
            let Some(text) = self.tool_inputs.remove(&id) else {
                continue;
            };
            emit(
                self.run,
                Event::ToolInputEnded {
                    session_id: self.run.session.info.id.clone(),
                    assistant_message_id: self.assistant_message_id.clone(),
                    id,
                    text,
                },
            )?;
        }
        Ok(())
    }
}

fn build_request(run: &Run) -> ModelRequest {
    run.resolution.request(
        system_prompt(run),
        crate::context::build_messages(&run.session),
        run.tools.definitions().to_vec(),
    )
}

fn system_prompt(run: &Run) -> String {
    let base = crate::prompt::render(&run.config.system_prompt, run.tools.definitions());
    crate::context::build_system_for_agent(
        &base,
        &run.session,
        &run.info,
        run.executor.workspace(),
        run.agent.system.as_deref(),
    )
}

fn append_user_message(run: &mut Run) -> Result<(), KernelError> {
    let mut parts = vec![ContentPart::Text {
        text: run.text.clone(),
    }];
    parts.extend(attachment_parts(&run.files));
    persist_message(
        run,
        Message {
            id: run.user_message_id.clone(),
            role: Role::User,
            parts,
            created_at: now_millis(),
            metadata: None,
        },
    )?;
    let stats = run.session.stats_mut();
    stats.turns = stats.turns.saturating_add(1);
    run.store.save_meta(&run.session)
}

fn attachment_parts(files: &[serde_json::Value]) -> Vec<ContentPart> {
    files
        .iter()
        .filter_map(|file| {
            let uri = file.get("uri")?.as_str()?.trim();
            if uri.is_empty() {
                return None;
            }
            let mime = file
                .get("mime")
                .and_then(|value| value.as_str())
                .unwrap_or("");
            let name = file.get("name").and_then(|value| value.as_str());
            Some(ContentPart::File {
                uri: uri.to_owned(),
                mime: mime.to_owned(),
                name: name.map(str::to_owned),
            })
        })
        .collect()
}

fn step_title_metadata(step_title: Option<String>) -> Option<BTreeMap<String, serde_json::Value>> {
    let title = step_title?;
    let title = title.trim();
    if title.is_empty() {
        return None;
    }
    let mut metadata = BTreeMap::new();
    metadata.insert(
        "stepTitle".to_owned(),
        serde_json::Value::String(title.to_owned()),
    );
    Some(metadata)
}

/// 助手消息的元数据：步骤标题、本次步骤使用的模型与该步骤实际发送的系统提示词字符数，
/// 供输入区上下文卡片在历史快照里恢复测量模型并按字符占比拆分提示词。
fn step_metadata(
    step_title: Option<String>,
    system_chars: u64,
    model: ModelSelection,
    usage: Option<TokenUsage>,
) -> Option<BTreeMap<String, serde_json::Value>> {
    let mut metadata = step_title_metadata(step_title).unwrap_or_default();
    if let Ok(model) = serde_json::to_value(model) {
        metadata.insert("model".to_owned(), model);
    }
    if system_chars > 0 {
        metadata.insert(
            "context".to_owned(),
            serde_json::json!([{ "key": "system", "chars": system_chars }]),
        );
    }
    if let Some(usage) = usage.filter(|usage| usage.total() > 0) {
        if let Ok(usage) = serde_json::to_value(usage) {
            metadata.insert("tokens".to_owned(), usage);
        }
    }
    (!metadata.is_empty()).then_some(metadata)
}

/// 记录一次完成的模型步骤：累计 token 与耗时统计并持久化到会话行。
fn record_step_usage(run: &mut Run, usage: TokenUsage, elapsed_ms: u64) -> Result<(), KernelError> {
    run.session.tokens_mut().accumulate(&usage);
    let stats = run.session.stats_mut();
    stats.steps = stats.steps.saturating_add(1);
    stats.model_time = stats.model_time.saturating_add(elapsed_ms);
    stats.output_tokens = stats.output_tokens.saturating_add(usage.output_total());
    let prompt_tokens = usage.prompt_tokens();
    if prompt_tokens > 0 {
        stats.context_tokens = prompt_tokens;
    }
    run.store.save_meta(&run.session)
}

fn persist_message(run: &mut Run, message: Message) -> Result<(), KernelError> {
    let session_id = run.session.info.id.clone();
    run.store.append_message(&session_id, &message)?;
    run.session.append(message.clone());
    run.bus.emit(
        run.store.as_ref(),
        &session_id,
        Event::MessageAppended {
            session_id: session_id.clone(),
            message,
        },
    )
}

fn persist_tool_result(run: &mut Run, result: ToolResult) -> Result<(), KernelError> {
    persist_message(
        run,
        Message {
            id: ids::message_id(),
            role: Role::Tool,
            parts: vec![ContentPart::ToolResult(result)],
            created_at: now_millis(),
            metadata: None,
        },
    )
}

fn finish_tool(
    run: &Run,
    assistant_message_id: &MessageId,
    call: &ToolCall,
    content: String,
    is_error: bool,
    error: Option<SessionError>,
    executed: bool,
) -> Result<ToolResult, KernelError> {
    let session_id = run.session.info.id.clone();
    match error {
        Some(error) => emit(
            run,
            Event::ToolFailed {
                session_id,
                assistant_message_id: assistant_message_id.clone(),
                id: call.id.clone(),
                error,
                executed,
            },
        )?,
        None => emit(
            run,
            Event::ToolSuccess {
                session_id,
                assistant_message_id: assistant_message_id.clone(),
                id: call.id.clone(),
                content: content.clone(),
                executed,
            },
        )?,
    }
    Ok(ToolResult {
        call_id: call.id.clone(),
        name: call.name.clone(),
        content,
        is_error,
    })
}

async fn execute_tool(
    run: &mut Run,
    assistant_message_id: &MessageId,
    call: ToolCall,
) -> Result<ToolResult, KernelError> {
    let session_id = run.session.info.id.clone();
    if !run.tools.contains(&call.name) {
        let error = tool_error("tool.execution", "tool is not available");
        return finish_tool(
            run,
            assistant_message_id,
            &call,
            "tool is not available".to_owned(),
            true,
            Some(error),
            false,
        );
    }

    let access = crate::permission::tool_access(&call, run.executor.workspace());
    let saved = crate::permission::saved_rules(run.store.as_ref())?;
    match crate::permission::evaluate(
        &run.agent.permissions,
        run.session.permissions.as_deref(),
        &saved,
        &access,
    ) {
        PermissionEffect::Deny => {
            let message = format!("Permission denied: {}", access.action);
            return finish_tool(
                run,
                assistant_message_id,
                &call,
                message.clone(),
                true,
                Some(tool_error("permission.denied", message)),
                false,
            );
        }
        PermissionEffect::Ask => {
            let request = run.permissions.request(
                &session_id,
                Some(assistant_message_id.as_str()),
                Some(&run.agent.id),
                &call,
                &access,
            );
            let request_id = request.request.id.clone();
            publish(
                run,
                Event::PermissionRequested {
                    request: request.request,
                },
            );
            let decision = tokio::select! {
                biased;
                _ = wait_cancelled(run.cancel.clone()) => {
                    run.permissions.withdraw(&request_id);
                    return finish_tool(
                        run,
                        assistant_message_id,
                        &call,
                        INTERRUPTED.to_owned(),
                        true,
                        Some(tool_error("aborted", INTERRUPTED)),
                        false,
                    );
                }
                reply = request.reply => {
                    reply.unwrap_or(PermissionResolution {
                        reply: PermissionReply::Reject,
                        message: None,
                    })
                }
            };
            if decision.reply == PermissionReply::Reject {
                let message = decision
                    .message
                    .unwrap_or_else(|| "permission rejected".to_owned());
                let error = tool_error("permission.rejected", message.clone());
                return finish_tool(
                    run,
                    assistant_message_id,
                    &call,
                    message,
                    true,
                    Some(error),
                    false,
                );
            }
        }
        PermissionEffect::Allow => {}
    }

    if call.name == crate::tool::question::NAME {
        return execute_question(run, assistant_message_id, &call).await;
    }

    let capture = capture_before(run, &call);
    let tool_started = now_millis();
    let execution = tokio::select! {
        biased;
        _ = wait_cancelled(run.cancel.clone()) => {
            return finish_tool(
                run,
                assistant_message_id,
                &call,
                INTERRUPTED.to_owned(),
                true,
                Some(tool_error("aborted", INTERRUPTED)),
                false,
            );
        }
        result = run.executor.execute(&call) => result,
    };
    let elapsed = now_millis().saturating_sub(tool_started).max(0) as u64;
    let stats = run.session.stats_mut();
    stats.tool_time = stats.tool_time.saturating_add(elapsed);
    run.store.save_meta(&run.session)?;
    if let Some(capture) = capture {
        let after = std::fs::read(&capture.path).ok();
        run.record_change(capture.file, capture.before, after);
    }
    match execution {
        Ok(output) => finish_tool(run, assistant_message_id, &call, output, false, None, true),
        Err(error) => {
            let failure = session_error(&error);
            finish_tool(
                run,
                assistant_message_id,
                &call,
                error.to_string(),
                true,
                Some(failure),
                true,
            )
        }
    }
}

const QUESTION_DISMISSED: &str = "The user dismissed this question";

/// 执行 `question` 工具：创建表单并阻塞等待用户答复或取消。
async fn execute_question(
    run: &mut Run,
    assistant_message_id: &MessageId,
    call: &ToolCall,
) -> Result<ToolResult, KernelError> {
    let questions = match crate::tool::question::parse(call.arguments.clone()) {
        Ok(questions) => questions,
        Err(error) => {
            let message = error.to_string();
            return finish_tool(
                run,
                assistant_message_id,
                call,
                message.clone(),
                true,
                Some(tool_error("tool.execution", message)),
                false,
            );
        }
    };
    let mut metadata = BTreeMap::new();
    metadata.insert("kind".to_owned(), json!("question"));
    metadata.insert(
        "tool".to_owned(),
        json!({
            "messageID": assistant_message_id.as_str(),
            "id": call.id,
        }),
    );
    let session_id = run.session.info.id.clone();
    let request = FormCreateRequest {
        id: None,
        title: "Questions".to_owned(),
        metadata: Some(metadata),
        fields: crate::tool::question::fields(&questions),
    };
    let (form, waiter) = match run.forms.ask(session_id.clone(), request) {
        Ok(created) => created,
        Err(error) => {
            let message = error.to_string();
            return finish_tool(
                run,
                assistant_message_id,
                call,
                message.clone(),
                true,
                Some(tool_error("tool.execution", message)),
                false,
            );
        }
    };
    let state = tokio::select! {
        biased;
        _ = wait_cancelled(run.cancel.clone()) => {
            let _ = run.forms.cancel(&session_id, &form.id, None);
            return finish_tool(
                run,
                assistant_message_id,
                call,
                INTERRUPTED.to_owned(),
                true,
                Some(tool_error("aborted", INTERRUPTED)),
                false,
            );
        }
        state = waiter => state.unwrap_or(FormState::Cancelled { message: None }),
    };
    match state {
        FormState::Answered { answer } => {
            let answers = crate::tool::question::answers(questions.len(), &answer);
            let content = crate::tool::question::model_content(&questions, &answers);
            finish_tool(run, assistant_message_id, call, content, false, None, true)
        }
        FormState::Cancelled {
            message: Some(message),
        } => finish_tool(
            run,
            assistant_message_id,
            call,
            message.clone(),
            true,
            Some(tool_error("tool.execution", message)),
            true,
        ),
        FormState::Cancelled { message: None } => {
            run.interrupted_by_tool = true;
            finish_tool(
                run,
                assistant_message_id,
                call,
                QUESTION_DISMISSED.to_owned(),
                true,
                Some(tool_error("aborted", QUESTION_DISMISSED)),
                false,
            )
        }
        FormState::Pending => Err(KernelError::InvalidRequest(
            "question form ended without an answer".to_owned(),
        )),
    }
}

struct Capture {
    path: PathBuf,
    file: String,
    before: Option<Vec<u8>>,
}

fn capture_before(run: &Run, call: &ToolCall) -> Option<Capture> {
    let workspace = run.executor.workspace()?;
    let path = crate::tool::diff_path(workspace, call)?;
    let before = std::fs::read(&path).ok();
    let file = path
        .strip_prefix(workspace)
        .unwrap_or(&path)
        .to_string_lossy()
        .replace('\\', "/");
    Some(Capture { path, file, before })
}

fn flush_changes(run: &mut Run, session_id: &SessionId) -> Result<(), KernelError> {
    if run.changes.is_empty() {
        return Ok(());
    }
    let mut changes = std::mem::take(&mut run.changes);
    changes.sort_by(|left, right| left.file.cmp(&right.file));
    let files: Vec<FileDiffInfo> = changes
        .iter()
        .filter_map(|change| {
            crate::diff::generate_bytes(
                &change.file,
                change.before.as_deref(),
                change.after.as_deref(),
            )
        })
        .collect();
    if files.is_empty() {
        return Ok(());
    }
    let data = serde_json::to_string(&files)
        .map_err(|error| KernelError::Storage(format!("failed to encode diff: {error}")))?;
    run.store
        .put_turn_diff(session_id, &run.user_message_id, &data)
}

fn session_error(error: &KernelError) -> SessionError {
    let (kind, status, retry_after_ms) = match error {
        KernelError::Provider(failure) => match &failure.kind {
            ProviderFailureKind::Status {
                status,
                retry_after_ms,
                ..
            } => ("provider.error".to_owned(), Some(*status), *retry_after_ms),
            ProviderFailureKind::Transport { timeout, .. } => {
                let kind = if *timeout {
                    "provider.timeout"
                } else {
                    "provider.transport"
                };
                (kind.to_owned(), None, None)
            }
            ProviderFailureKind::Protocol => ("provider.protocol".to_owned(), None, None),
        },
        KernelError::InvalidRequest(_) => ("invalid".to_owned(), None, None),
        _ => ("error".to_owned(), None, None),
    };
    SessionError {
        kind,
        message: error.to_string(),
        status,
        response: None,
        retry_after_ms,
    }
}

fn tool_error(kind: &str, message: impl Into<String>) -> SessionError {
    SessionError {
        kind: kind.to_owned(),
        message: message.into(),
        status: None,
        response: None,
        retry_after_ms: None,
    }
}

/// 写入 durable 日志并广播给实时订阅者。
fn emit(run: &Run, event: Event) -> Result<(), KernelError> {
    run.bus
        .emit(run.store.as_ref(), &run.session.info.id, event)
}

fn publish(run: &Run, event: Event) {
    run.bus.publish(event);
}

fn cancelled(run: &Run) -> bool {
    *run.cancel.borrow()
}

async fn wait_cancelled(mut cancel: watch::Receiver<bool>) {
    let _ = cancel.wait_for(|cancelled| *cancelled).await;
}

/// 等待重试前的退避；期间收到取消信号返回 `false`。
async fn wait_delay(cancel: &watch::Receiver<bool>, delay_ms: u64) -> bool {
    tokio::select! {
        biased;
        _ = wait_cancelled(cancel.clone()) => false,
        _ = tokio::time::sleep(std::time::Duration::from_millis(delay_ms)) => true,
    }
}
