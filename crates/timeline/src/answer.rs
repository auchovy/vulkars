// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 回答时间线（answer timeline）投影。
//!
//! 对应 `packages/session-ui/src/answer/project.ts`：把消息窗口切成轮次，
//! 产出节点、过程分组、折叠结构与变更文件汇总。

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

use crate::message::{AssistantContent, IdleOutcome, SessionMessageInfo, ToolPart};
use crate::shared::{Shared, SharedText};
use crate::tool::{
    MEMORY_SAVE_CALL, current_tool_metadata, execute_tool_calls, memory_call_part, tool_activity,
    tool_description, tool_label, tool_mark, tool_summary,
};
use crate::turn_phase::is_interrupted_error;
use crate::types::{
    ActivityCount, ChangedFile, ContextChange, ContextItem, ContextSource, GroupItem, GroupTree,
    NodePayload, NoticeKind, ProcessActivity, SettledMemory, Snapshot, TimelineChild,
    TimelineEntry, TimelineGroup, TimelineNode, TimelineTurn, TurnStatus, WakeOutcome, WakeReport,
    WakeSource,
};

static WAKE_WRAPPER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"^<(shell|subagent)\b(?:\s+[A-Za-z0-9_-]+="[^"]*")*\s*>([\s\S]*)</(shell|subagent)>$"#,
    )
    .unwrap()
});
static COMMAND_ATTR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"\bcommand="([^"]*)""#).unwrap());
static REMINDER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s)^<system-reminder\b[^>]*>(.*?)</system-reminder>$").unwrap());
static REASONING_BREAK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\n\s*\n").unwrap());
static REASONING_HASH: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^#+\s*").unwrap());

/// 扫描阶段所需的上一版快照。
fn reuse_payload(previous: Option<&NodePayload>, next: NodePayload) -> NodePayload {
    let Some(previous) = previous else {
        return next;
    };
    let same = match (&next, previous) {
        (
            NodePayload::Input {
                text,
                files,
                agents,
                skills,
                created,
            },
            NodePayload::Input {
                text: prev_text,
                files: prev_files,
                agents: prev_agents,
                skills: prev_skills,
                created: prev_created,
            },
        ) => {
            text == prev_text
                && same_files(prev_files.as_deref(), files.as_deref())
                && agents == prev_agents
                && skills == prev_skills
                && created == prev_created
        }
        (
            NodePayload::Assistant { text, streaming },
            NodePayload::Assistant {
                text: prev_text,
                streaming: prev_streaming,
            },
        )
        | (
            NodePayload::Reasoning { text, streaming },
            NodePayload::Reasoning {
                text: prev_text,
                streaming: prev_streaming,
            },
        ) => text == prev_text && streaming == prev_streaming,
        (NodePayload::Tool { tool }, NodePayload::Tool { tool: prev_tool }) => tool == prev_tool,
        (
            NodePayload::Notice {
                text,
                detail,
                notice,
                memories,
                wake,
            },
            NodePayload::Notice {
                text: prev_text,
                detail: prev_detail,
                notice: prev_notice,
                memories: prev_memories,
                wake: prev_wake,
            },
        ) => {
            text == prev_text
                && detail == prev_detail
                && notice == prev_notice
                && memories == prev_memories
                && same_wake(prev_wake.as_ref(), wake.as_ref())
        }
        (
            NodePayload::Context { sources, change },
            NodePayload::Context {
                sources: prev_sources,
                change: prev_change,
            },
        ) => change == prev_change && sources == prev_sources,
        (NodePayload::Error { text }, NodePayload::Error { text: prev_text }) => text == prev_text,
        (
            NodePayload::Retry { attempt, text },
            NodePayload::Retry {
                attempt: prev_attempt,
                text: prev_text,
            },
        ) => attempt == prev_attempt && text == prev_text,
        _ => false,
    };
    if same { previous.clone() } else { next }
}

fn same_wake(previous: Option<&WakeReport>, next: Option<&WakeReport>) -> bool {
    previous == next
}

fn same_files(previous: Option<&[Value]>, next: Option<&[Value]>) -> bool {
    match (previous, next) {
        (None, None) => true,
        (Some(previous), Some(next)) if previous.len() == next.len() => previous
            .iter()
            .zip(next.iter())
            .all(|(left, right)| same_file(left, right)),
        _ => false,
    }
}

fn same_file(previous: &Value, next: &Value) -> bool {
    let (Some(previous), Some(next)) = (previous.as_object(), next.as_object()) else {
        return false;
    };
    if previous.get("mime") != next.get("mime") || previous.get("name") != next.get("name") {
        return false;
    }
    let previous_source = previous.get("source").and_then(Value::as_object);
    let next_source = next.get("source").and_then(Value::as_object);
    let previous_type = previous_source
        .and_then(|source| source.get("type"))
        .and_then(Value::as_str);
    let next_type = next_source
        .and_then(|source| source.get("type"))
        .and_then(Value::as_str);
    if previous_type == Some("uri") {
        return next_type == Some("uri")
            && previous_source.and_then(|source| source.get("uri"))
                == next_source.and_then(|source| source.get("uri"));
    }
    next_type == Some("inline")
}

fn reuse_node(previous: Option<&Shared<TimelineNode>>, next: TimelineNode) -> Shared<TimelineNode> {
    match previous {
        Some(previous) if same_node(previous, &next) => previous.clone(),
        _ => Shared::new(next),
    }
}

fn same_node(left: &TimelineNode, right: &TimelineNode) -> bool {
    left.key == right.key
        && left.turn == right.turn
        && left.message_id == right.message_id
        && left.part_id == right.part_id
        && left.group_tree == right.group_tree
        && left.hidden == right.hidden
        && left.payload == right.payload
}

fn reuse_turn(previous: Option<&TimelineTurn>, next: TimelineTurn) -> TimelineTurn {
    match previous {
        Some(previous) if *previous == next => previous.clone(),
        _ => next,
    }
}

fn reuse_entries(
    previous: Option<&Shared<Vec<TimelineEntry>>>,
    next: Vec<TimelineEntry>,
) -> Shared<Vec<TimelineEntry>> {
    let Some(previous) = previous else {
        return Shared::new(next);
    };
    if previous.len() == next.len()
        && previous
            .iter()
            .zip(next.iter())
            .all(|(left, right)| same_entry(left, right))
    {
        previous.clone()
    } else {
        Shared::new(next)
    }
}

fn same_entry(left: &TimelineEntry, right: &TimelineEntry) -> bool {
    match (left, right) {
        (TimelineEntry::Node { key: left_key }, TimelineEntry::Node { key: right_key }) => {
            left_key == right_key
        }
        (
            TimelineEntry::Fold {
                turn: left_turn,
                key: left_key,
                children: left_children,
            },
            TimelineEntry::Fold {
                turn: right_turn,
                key: right_key,
                children: right_children,
            },
        ) => {
            left_turn == right_turn
                && left_key == right_key
                && same_children(left_children, right_children)
        }
        _ => false,
    }
}

fn same_children(previous: &[TimelineChild], next: &[TimelineChild]) -> bool {
    previous.len() == next.len()
        && previous
            .iter()
            .zip(next.iter())
            .all(|(left, right)| same_child(left, right))
}

fn same_child(left: &TimelineChild, right: &TimelineChild) -> bool {
    match (left, right) {
        (TimelineChild::Group { key: left_key }, TimelineChild::Group { key: right_key })
        | (TimelineChild::Node { key: left_key }, TimelineChild::Node { key: right_key }) => {
            left_key == right_key
        }
        _ => false,
    }
}

fn reuse_group(
    previous: Option<&Shared<TimelineGroup>>,
    next: TimelineGroup,
) -> Shared<TimelineGroup> {
    match previous {
        Some(previous) if same_group(previous, &next) => previous.clone(),
        _ => Shared::new(next),
    }
}

fn same_group(left: &TimelineGroup, right: &TimelineGroup) -> bool {
    left == right
}

fn reuse_changes(previous: Option<&[ChangedFile]>, next: Vec<ChangedFile>) -> Vec<ChangedFile> {
    match previous {
        Some(previous) if previous == next.as_slice() => previous.to_vec(),
        _ => next,
    }
}

/// 统计一轮中工具结果记录的文件变更。
fn turn_changes(nodes: &[StoredNode], turn: usize) -> Vec<ChangedFile> {
    let mut changed: Vec<ChangedFile> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    for slot in nodes {
        let node = &slot.node;
        if node.turn != turn || node.is_hidden() {
            continue;
        }
        let NodePayload::Tool { tool } = &node.payload else {
            continue;
        };
        let Some(Value::Array(files)) = tool
            .state
            .metadata()
            .and_then(|metadata| metadata.get("files"))
        else {
            continue;
        };
        for diff in files {
            let Some(file) = changed_file_diff(diff) else {
                continue;
            };
            if let Some(&at) = index.get(&file.path) {
                changed[at].additions += file.additions;
                changed[at].deletions += file.deletions;
                continue;
            }
            index.insert(file.path.clone(), changed.len());
            changed.push(file);
        }
    }
    changed
}

fn changed_file_diff(value: &Value) -> Option<ChangedFile> {
    let object = value.as_object()?;
    let file = object.get("file")?.as_str()?;
    object.get("patch")?.as_str()?;
    let additions = object.get("additions")?.as_f64()?;
    let deletions = object.get("deletions")?.as_f64()?;
    let status = object.get("status")?.as_str()?;
    if !matches!(status, "added" | "deleted" | "modified") {
        return None;
    }
    if additions <= 0.0 && deletions <= 0.0 {
        return None;
    }
    Some(ChangedFile {
        path: file.to_string(),
        additions: additions as i64,
        deletions: deletions as i64,
    })
}

fn step_title_of(message: &SessionMessageInfo) -> Option<String> {
    let value = message.metadata()?.get("stepTitle")?.as_str()?.trim();
    if value.is_empty() {
        None
    } else {
        Some(value.to_string())
    }
}

/// 解码存储的注入源列表；格式不合法时返回 `None`。
pub fn decode_context_sources(input: Option<&[Value]>) -> Option<Vec<ContextSource>> {
    let input = input?;
    input
        .iter()
        .map(|value| serde_json::from_value::<ContextSource>(value.clone()).ok())
        .collect()
}

fn injected_context(message: &SessionMessageInfo) -> Option<Vec<ContextSource>> {
    let metadata = message.metadata()?;
    let value = metadata.get("context")?;
    let sources: Vec<ContextSource> = serde_json::from_value(value.clone()).ok()?;
    let sources: Vec<ContextSource> = sources
        .into_iter()
        .filter(|source| source.key != "memory")
        .collect();
    if sources.is_empty() {
        None
    } else {
        Some(sources)
    }
}

fn context_body(source: &ContextSource) -> Option<&str> {
    source
        .text
        .as_deref()
        .or(source.hash.as_deref())
}

fn context_item_body(item: &ContextItem) -> Option<&str> {
    item.text.as_deref().or(item.hash.as_deref())
}

fn same_context_source(previous: Option<&ContextSource>, next: &ContextSource) -> bool {
    let Some(previous) = previous else {
        return false;
    };
    if previous.key != next.key
        || previous.chars != next.chars
        || context_body(previous) != context_body(next)
    {
        return false;
    }
    let left = previous.items.as_deref().unwrap_or(&[]);
    let right = next.items.as_deref().unwrap_or(&[]);
    left.len() == right.len()
        && left
            .iter()
            .zip(right.iter())
            .all(|(left, right)| same_context_item(left, right))
}

fn same_context_item(left: &ContextItem, right: &ContextItem) -> bool {
    left.name == right.name
        && left.chars == right.chars
        && context_item_body(left) == context_item_body(right)
}

fn message_text_description(message: &SessionMessageInfo) -> (Option<&str>, Option<&str>) {
    match message {
        SessionMessageInfo::Synthetic(message) => {
            (Some(&message.text), message.description.as_deref())
        }
        SessionMessageInfo::System(message) => {
            (Some(&message.text), message.description.as_deref())
        }
        SessionMessageInfo::Skill(message) => (Some(&message.text), None),
        _ => (None, None),
    }
}

fn notice_copy(message: &SessionMessageInfo) -> Option<NodePayload> {
    if message
        .metadata()
        .is_some_and(|metadata| metadata.contains_key("revert"))
    {
        return None;
    }
    let (text, description) = message_text_description(message);
    let body = text.map(|value| SharedText::from(value.trim()));
    let marker = message
        .metadata()
        .and_then(|metadata| metadata.get("notice"))
        .and_then(Value::as_str);
    let notice = |detail: Option<SharedText>, kind: NoticeKind| NodePayload::Notice {
        text: SharedText::default(),
        detail,
        notice: Some(kind),
        memories: None,
        wake: None,
    };
    if marker == Some("instructions")
        || description.is_some_and(|value| value.trim().starts_with("Instructions updated: "))
    {
        return Some(notice(body, NoticeKind::InstructionsUpdated));
    }
    if marker == Some("background") {
        return Some(notice(body, NoticeKind::Background));
    }
    if marker == Some("memory")
        || message
            .metadata()
            .and_then(|metadata| metadata.get("memories"))
            .is_some_and(Value::is_array)
    {
        let memories = message
            .metadata()
            .and_then(|metadata| metadata.get("memories"))
            .and_then(|value| serde_json::from_value::<Vec<SettledMemory>>(value.clone()).ok())
            .unwrap_or_default();
        return Some(NodePayload::Notice {
            text: SharedText::default(),
            detail: body,
            notice: Some(NoticeKind::Memory),
            memories: Some(memories),
            wake: None,
        });
    }
    if marker == Some("context") {
        return Some(notice(
            reminder_body(body.as_deref()).map(SharedText::new),
            NoticeKind::Context,
        ));
    }
    if let Some(reminder) = reminder_body(body.as_deref()) {
        return Some(notice(
            Some(SharedText::new(reminder)),
            NoticeKind::SystemReminder,
        ));
    }
    let text = description
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(SharedText::from)
        .or_else(|| first_line(body.as_deref()).map(SharedText::new))?;
    let detail = body.filter(|value| !value.is_empty() && value.as_str() != text.as_str());
    Some(NodePayload::Notice {
        text,
        detail,
        notice: None,
        memories: None,
        wake: None,
    })
}

fn first_line(text: Option<&str>) -> Option<String> {
    text?
        .split('\n')
        .find(|line| !line.trim().is_empty())
        .map(|line| line.trim().to_string())
}

fn reminder_body(text: Option<&str>) -> Option<String> {
    let captures = REMINDER.captures(text?)?;
    let body = captures.get(1)?.as_str().trim();
    if body.is_empty() {
        None
    } else {
        Some(body.to_string())
    }
}

fn background_wake(
    message: &SessionMessageInfo,
    pending_input_ids: Option<&HashSet<String>>,
) -> Option<WakeReport> {
    let SessionMessageInfo::Synthetic(message) = message else {
        return None;
    };
    if pending_input_ids.is_some_and(|pending| pending.contains(&message.base.id)) {
        return None;
    }
    let source = match message
        .base
        .metadata
        .as_ref()
        .and_then(|metadata| metadata.get("source"))
        .and_then(Value::as_str)
    {
        Some("shell") => WakeSource::Shell,
        Some("subagent") => WakeSource::Subagent,
        _ => return None,
    };
    let state = message
        .base
        .metadata
        .as_ref()
        .and_then(|metadata| metadata.get("state"))
        .and_then(Value::as_str);
    let outcome = match state {
        Some("error") => WakeOutcome::Error,
        Some("cancelled") => WakeOutcome::Cancelled,
        _ => WakeOutcome::Completed,
    };
    let agent = message
        .base
        .metadata
        .as_ref()
        .and_then(|metadata| metadata.get("agent"))
        .and_then(Value::as_str)
        .filter(|agent| !agent.is_empty())
        .map(ToString::to_string);
    let raw = message.text.trim();
    let wrapped = WAKE_WRAPPER.captures(raw).filter(|captures| {
        captures.get(1).map(|value| value.as_str()) == captures.get(3).map(|value| value.as_str())
    });
    let output = wrapped
        .as_ref()
        .and_then(|captures| captures.get(2))
        .map(|value| value.as_str())
        .unwrap_or(raw)
        .trim()
        .to_string();
    let command = match source {
        WakeSource::Shell => message
            .description
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(ToString::to_string)
            .or_else(|| {
                COMMAND_ATTR
                    .captures(raw)
                    .and_then(|captures| captures.get(1))
                    .map(|value| value.as_str().to_string())
            }),
        WakeSource::Subagent => None,
    };
    Some(WakeReport {
        source,
        outcome,
        agent,
        command,
        output,
    })
}

fn prompt_text(message: &SessionMessageInfo) -> SharedText {
    let Some(user) = message.as_user() else {
        return SharedText::default();
    };
    let Some(metadata) = user.base.metadata.as_ref() else {
        return user.text.clone();
    };
    if !metadata.contains_key("delivery") {
        return user.text.clone();
    }
    metadata
        .get("displayText")
        .and_then(Value::as_str)
        .map(SharedText::from)
        .unwrap_or_else(|| user.text.clone())
}

fn turn_has_work(draft: &TurnDraft) -> bool {
    draft.nodes.iter().any(|slot| {
        !matches!(
            slot.node.payload,
            NodePayload::Notice { .. } | NodePayload::Input { .. }
        )
    })
}

struct StepTitle {
    title: String,
    streaming: bool,
}

#[derive(Default)]
struct NodeMeta {
    key: String,
    message_id: String,
    group_tree: Option<GroupTree>,
    part_id: Option<String>,
    hidden: Option<bool>,
}

struct StoredNode {
    id: usize,
    node: Shared<TimelineNode>,
}

struct TurnDraft {
    turn: usize,
    nodes: Vec<StoredNode>,
    started_at: Option<i64>,
    completed_at: Option<i64>,
    failure: Option<TurnStatus>,
    idle: bool,
    error_node: Option<usize>,
    retry_node: Option<usize>,
}

impl TurnDraft {
    fn new(turn: usize, started_at: Option<i64>) -> Self {
        Self {
            turn,
            nodes: Vec::new(),
            started_at,
            completed_at: None,
            failure: None,
            idle: false,
            error_node: None,
            retry_node: None,
        }
    }
}

struct Projector<'a> {
    previous: Option<&'a Snapshot>,
    drafts: Vec<TurnDraft>,
    current: Option<usize>,
    step_titles: HashMap<String, StepTitle>,
    injected: Option<HashMap<String, ContextSource>>,
    next_node_id: usize,
    pending_input_ids: Option<&'a HashSet<String>>,
}

impl<'a> Projector<'a> {
    fn open_turn(&mut self, started_at: Option<i64>) -> usize {
        if let Some(current) = self.current {
            return current;
        }
        self.drafts
            .push(TurnDraft::new(self.drafts.len() + 1, started_at));
        let index = self.drafts.len() - 1;
        self.current = Some(index);
        index
    }

    fn push(&mut self, draft_index: usize, payload: NodePayload, meta: NodeMeta) -> usize {
        let previous_node = self
            .previous
            .and_then(|snapshot| snapshot.nodes.get(&meta.key));

        let payload = reuse_payload(previous_node.map(|node| &node.payload), payload);
        let next = TimelineNode {
            key: meta.key,
            turn: self.drafts[draft_index].turn,
            message_id: Some(meta.message_id),
            part_id: meta.part_id,
            group_tree: meta.group_tree,
            hidden: meta.hidden,
            payload,
        };
        let node = reuse_node(previous_node, next);
        let id = self.next_node_id;
        self.next_node_id += 1;
        self.drafts[draft_index].nodes.push(StoredNode { id, node });
        id
    }

    fn drop_node(&mut self, draft_index: usize, id: usize) {
        self.drafts[draft_index].nodes.retain(|slot| slot.id != id);
    }

    fn supersede(&mut self, draft_index: usize) {
        if let Some(id) = self.drafts[draft_index].error_node.take() {
            self.drop_node(draft_index, id);
        }
        if let Some(id) = self.drafts[draft_index].retry_node.take() {
            self.drop_node(draft_index, id);
        }
        self.drafts[draft_index].failure = None;
        self.drafts[draft_index].idle = false;
    }
}

/// 把消息窗口投影为有序轮次、过程分组与折叠结构。
///
/// `previous` 是上一次投影的结果：内容未变的节点、分组、轮次和条目沿用旧值，
/// 使流式增量只改动实际变化的那一行。
pub fn project_timeline(
    messages: &[&SessionMessageInfo],
    previous: Option<&Snapshot>,
    pending_input_ids: Option<&HashSet<String>>,
) -> Snapshot {
    let mut projector = Projector {
        previous,
        drafts: Vec::new(),
        current: None,
        step_titles: HashMap::new(),
        injected: None,
        next_node_id: 0,
        pending_input_ids,
    };

    for message in messages {
        let message = *message;
        let message_id = message.id().to_string();
        if let Some(user) = message.as_user() {
            let draft_index = match projector.current {
                Some(index) if !projector.drafts[index].idle => index,
                _ => {
                    projector.drafts.push(TurnDraft::new(
                        projector.drafts.len() + 1,
                        Some(user.base.time.created),
                    ));
                    let index = projector.drafts.len() - 1;
                    projector.current = Some(index);
                    index
                }
            };
            projector.push(
                draft_index,
                NodePayload::Input {
                    text: prompt_text(message),
                    files: user.files.clone(),
                    agents: user.agents.clone(),
                    skills: user.skills.clone(),
                    created: user.base.time.created,
                },
                NodeMeta {
                    key: format!("input:{message_id}"),
                    message_id: message_id.clone(),
                    group_tree: Some(GroupTree::Exchange),
                    part_id: Some(format!("{message_id}:text:0")),
                    hidden: None,
                },
            );
            continue;
        }

        let draft_index = projector.open_turn(Some(message.time().created));

        if let SessionMessageInfo::Shell(shell) = message {
            projector.drafts[draft_index].idle = false;
            projector.push(
                draft_index,
                NodePayload::Notice {
                    text: SharedText::from(shell.command.as_str()),
                    detail: None,
                    notice: None,
                    memories: None,
                    wake: None,
                },
                NodeMeta {
                    key: format!("shell:{message_id}"),
                    message_id: message_id.clone(),
                    group_tree: Some(GroupTree::Turn),
                    ..Default::default()
                },
            );
            continue;
        }

        if let SessionMessageInfo::Idle(idle) = message {
            projector.drafts[draft_index].idle = true;
            if let Some(id) = projector.drafts[draft_index].retry_node.take() {
                projector.drop_node(draft_index, id);
            }
            if idle.outcome != IdleOutcome::Succeeded
                && projector.drafts[draft_index].failure.is_none()
            {
                if idle.outcome == IdleOutcome::Failed {
                    projector.drafts[draft_index].failure = Some(TurnStatus::Failed);
                    if let Some(error) = &idle.error {
                        if projector.drafts[draft_index].error_node.is_none() {
                            let id = projector.push(
                                draft_index,
                                NodePayload::Error {
                                    text: SharedText::from(error.message.as_str()),
                                },
                                NodeMeta {
                                    key: format!("error:{message_id}"),
                                    message_id: message_id.clone(),
                                    group_tree: Some(GroupTree::Turn),
                                    ..Default::default()
                                },
                            );
                            projector.drafts[draft_index].error_node = Some(id);
                        }
                    }
                } else {
                    projector.drafts[draft_index].failure = Some(TurnStatus::Stopped);
                }
            }
            continue;
        }

        if let Some(assistant) = message.as_assistant() {
            let streaming = assistant.base.time.completed.is_none();
            projector.supersede(draft_index);
            if let Some(context) = injected_context(message) {
                let mut incoming = HashMap::new();
                for source in &context {
                    let identity =
                        format!("{}\0{}", source.key, source.layer.as_deref().unwrap_or(""));
                    incoming.insert(identity, source.clone());
                }
                let changed: Vec<ContextSource> = context
                    .iter()
                    .filter(|source| {
                        let identity =
                            format!("{}\0{}", source.key, source.layer.as_deref().unwrap_or(""));
                        let previous = projector
                            .injected
                            .as_ref()
                            .and_then(|injected| injected.get(&identity));
                        !same_context_source(previous, source)
                    })
                    .cloned()
                    .collect();
                if !changed.is_empty() {
                    let baseline = projector.injected.is_none();
                    let sources = if baseline { context.clone() } else { changed };
                    let change = if baseline {
                        ContextChange::Inject
                    } else {
                        ContextChange::Change
                    };
                    projector.push(
                        draft_index,
                        NodePayload::Context { sources, change },
                        NodeMeta {
                            key: format!("context:{message_id}"),
                            message_id: message_id.clone(),
                            group_tree: Some(GroupTree::Turn),
                            ..Default::default()
                        },
                    );
                }
                projector.injected = Some(incoming);
            }
            if let Some(completed) = assistant.base.time.completed {
                projector.drafts[draft_index].completed_at = Some(completed);
            }
            if let Some(title) = step_title_of(message) {
                projector
                    .step_titles
                    .insert(message_id.clone(), StepTitle { title, streaming });
            }
            let mut text_ordinal = 0u32;
            let mut reasoning_ordinal = 0u32;
            for content in &assistant.content {
                match content {
                    AssistantContent::Text { text, .. } => {
                        let ordinal = text_ordinal;
                        text_ordinal += 1;
                        if text.trim().is_empty() {
                            continue;
                        }
                        projector.push(
                            draft_index,
                            NodePayload::Assistant {
                                text: text.clone(),
                                streaming,
                            },
                            NodeMeta {
                                key: format!("assistant:{message_id}:{ordinal}"),
                                message_id: message_id.clone(),
                                group_tree: None,
                                part_id: Some(format!("{message_id}:text:{ordinal}")),
                                hidden: None,
                            },
                        );
                    }
                    AssistantContent::Reasoning { text, .. } => {
                        let ordinal = reasoning_ordinal;
                        reasoning_ordinal += 1;
                        if text.trim().is_empty() {
                            continue;
                        }
                        projector.push(
                            draft_index,
                            NodePayload::Reasoning {
                                text: text.clone(),
                                streaming,
                            },
                            NodeMeta {
                                key: format!("reasoning:{message_id}:{ordinal}"),
                                message_id: message_id.clone(),
                                group_tree: Some(GroupTree::Process),
                                part_id: Some(format!("{message_id}:reasoning:{ordinal}")),
                                hidden: Some(false),
                            },
                        );
                    }
                    AssistantContent::Tool(tool) => {
                        push_tool_content(&mut projector, draft_index, &message_id, tool);
                    }
                }
            }
            if let Some(retry) = &assistant.retry {
                if assistant.error.is_none() {
                    let id = projector.push(
                        draft_index,
                        NodePayload::Retry {
                            attempt: retry.attempt,
                            text: SharedText::from(retry.error.message.as_str()),
                        },
                        NodeMeta {
                            key: format!("retry:{message_id}"),
                            message_id: message_id.clone(),
                            group_tree: Some(GroupTree::Turn),
                            ..Default::default()
                        },
                    );
                    projector.drafts[draft_index].retry_node = Some(id);
                }
            }
            if let Some(error) = &assistant.error {
                let interrupted = is_interrupted_error(error);
                projector.drafts[draft_index].failure = Some(if interrupted {
                    TurnStatus::Stopped
                } else {
                    TurnStatus::Failed
                });
                if !interrupted {
                    let id = projector.push(
                        draft_index,
                        NodePayload::Error {
                            text: SharedText::from(error.message.as_str()),
                        },
                        NodeMeta {
                            key: format!("error:{message_id}"),
                            message_id: message_id.clone(),
                            group_tree: Some(GroupTree::Turn),
                            ..Default::default()
                        },
                    );
                    projector.drafts[draft_index].error_node = Some(id);
                }
            }
            continue;
        }

        let copy = notice_copy(message);
        let wake = background_wake(message, projector.pending_input_ids);
        if let (Some(copy), Some(wake)) = (copy.clone(), wake) {
            if turn_has_work(&projector.drafts[draft_index]) {
                projector.drafts.push(TurnDraft::new(
                    projector.drafts.len() + 1,
                    Some(message.time().created),
                ));
                let segment = projector.drafts.len() - 1;
                projector.current = Some(segment);
                let NodePayload::Notice {
                    text,
                    detail,
                    notice,
                    memories,
                    ..
                } = copy
                else {
                    unreachable!();
                };
                projector.push(
                    segment,
                    NodePayload::Notice {
                        text,
                        detail,
                        notice,
                        memories,
                        wake: Some(wake),
                    },
                    NodeMeta {
                        key: format!("notice:{message_id}"),
                        message_id: message_id.clone(),
                        group_tree: Some(GroupTree::Turn),
                        ..Default::default()
                    },
                );
                continue;
            }
        }
        if let Some(copy) = copy {
            projector.push(
                draft_index,
                copy,
                NodeMeta {
                    key: format!("notice:{message_id}"),
                    message_id: message_id.clone(),
                    group_tree: Some(GroupTree::Turn),
                    ..Default::default()
                },
            );
        }
    }

    build_snapshot(
        previous,
        std::mem::take(&mut projector.drafts),
        &projector.step_titles,
    )
}

fn push_tool_content(
    projector: &mut Projector<'_>,
    draft_index: usize,
    message_id: &str,
    tool: &Shared<ToolPart>,
) {
    if tool.name == "execute" {
        let calls = execute_tool_calls(current_tool_metadata(tool));
        let mut saves = 0usize;
        let mut script = false;
        for call in &calls {
            if call.tool == MEMORY_SAVE_CALL {
                projector.push(
                    draft_index,
                    NodePayload::Tool {
                        tool: Shared::new(memory_call_part(tool, call, saves)),
                    },
                    NodeMeta {
                        key: format!("tool:{message_id}:{}:memory:{saves}", tool.id),
                        message_id: message_id.to_string(),
                        group_tree: Some(GroupTree::Process),
                        part_id: Some(tool.id.clone()),
                        hidden: None,
                    },
                );
                saves += 1;
                continue;
            }
            if script {
                continue;
            }
            script = true;
            projector.push(
                draft_index,
                NodePayload::Tool { tool: tool.clone() },
                NodeMeta {
                    key: format!("tool:{message_id}:{}", tool.id),
                    message_id: message_id.to_string(),
                    group_tree: Some(GroupTree::Process),
                    part_id: Some(tool.id.clone()),
                    hidden: None,
                },
            );
        }
        if !script && saves == 0 {
            projector.push(
                draft_index,
                NodePayload::Tool { tool: tool.clone() },
                NodeMeta {
                    key: format!("tool:{message_id}:{}", tool.id),
                    message_id: message_id.to_string(),
                    group_tree: Some(GroupTree::Process),
                    part_id: Some(tool.id.clone()),
                    hidden: None,
                },
            );
        }
        return;
    }
    projector.push(
        draft_index,
        NodePayload::Tool { tool: tool.clone() },
        NodeMeta {
            key: format!("tool:{message_id}:{}", tool.id),
            message_id: message_id.to_string(),
            group_tree: Some(GroupTree::Process),
            part_id: Some(tool.id.clone()),
            hidden: None,
        },
    );
}

fn build_snapshot(
    previous: Option<&Snapshot>,
    drafts: Vec<TurnDraft>,
    step_titles: &HashMap<String, StepTitle>,
) -> Snapshot {
    let mut entries: Vec<TimelineEntry> = Vec::new();
    let mut nodes: HashMap<String, Shared<TimelineNode>> = HashMap::new();
    let mut groups: HashMap<String, Shared<TimelineGroup>> = HashMap::new();
    let mut turns: HashMap<usize, TimelineTurn> = HashMap::new();
    let mut changes: HashMap<usize, Vec<ChangedFile>> = HashMap::new();
    let total_drafts = drafts.len();

    for (draft_index, mut draft) in drafts.into_iter().enumerate() {
        finish_turn_nodes(&mut draft);
        let last_turn = draft_index + 1 == total_drafts;
        let finished = finish_turn(previous, &draft, last_turn, step_titles, &mut entries);
        for (key, group) in finished.groups {
            groups.insert(key, group);
        }
        turns.insert(draft.turn, finished.turn);
        changes.insert(draft.turn, finished.changes);
        for slot in draft.nodes {
            nodes.insert(slot.node.key.clone(), slot.node);
        }
    }

    Snapshot {
        entries: reuse_entries(previous.map(|snapshot| &snapshot.entries), entries),
        nodes,
        groups,
        turns,
        changes,
    }
}

fn finish_turn_nodes(draft: &mut TurnDraft) {
    let has_context = draft
        .nodes
        .iter()
        .any(|slot| matches!(slot.node.payload, NodePayload::Context { .. }));
    if !has_context {
        return;
    }
    draft.nodes.retain(|slot| {
        !matches!(
            &slot.node.payload,
            NodePayload::Notice {
                notice: Some(NoticeKind::Context),
                ..
            }
        )
    });
}

struct FinishedTurn {
    groups: Vec<(String, Shared<TimelineGroup>)>,
    turn: TimelineTurn,
    changes: Vec<ChangedFile>,
}

struct Run {
    key: String,
    members: Vec<usize>,
}

struct TurnLayout {
    children: Vec<TimelineChild>,
    wake_keys: Vec<String>,
    runs: Vec<Run>,
    splits: HashMap<String, usize>,
    first_input: Option<usize>,
}

impl TurnLayout {
    fn attach_group(&mut self, members: Vec<usize>, nodes: &[StoredNode]) {
        let at = self.children.len();
        let split = self.splits.values().any(|&value| value == at);
        let previous_key = if at > 0 {
            match &self.children[at - 1] {
                TimelineChild::Group { key } => Some(key.clone()),
                TimelineChild::Node { .. } => None,
            }
        } else {
            None
        };
        if !split {
            if let Some(key) = previous_key {
                if let Some(owner) = self.runs.iter_mut().find(|run| run.key == key) {
                    owner.members.extend(members);
                    return;
                }
            }
        }
        let first_key = members
            .first()
            .map(|&index| nodes[index].node.key.as_str())
            .unwrap_or("");
        let key = format!("group:{first_key}");
        self.runs.push(Run {
            key: key.clone(),
            members,
        });
        self.children.push(TimelineChild::Group { key });
    }
}

fn flush_run(run: &mut Vec<usize>, layout: &mut TurnLayout, nodes: &[StoredNode]) {
    if run.is_empty() {
        return;
    }
    let injected = run.iter().any(|&index| {
        matches!(
            nodes[index].node.payload,
            NodePayload::Notice { .. } | NodePayload::Context { .. }
        )
    });
    let has_process = run
        .iter()
        .any(|&index| nodes[index].node.group_tree == Some(GroupTree::Process));
    if !injected && !has_process {
        for &index in run.iter() {
            layout.children.push(TimelineChild::Node {
                key: nodes[index].node.key.clone(),
            });
        }
        run.clear();
        return;
    }
    let members = std::mem::take(run);
    layout.attach_group(members, nodes);
}

fn tail_reply(nodes: &[StoredNode]) -> Option<usize> {
    let tail = nodes.iter().rposition(|slot| {
        matches!(
            &slot.node.payload,
            NodePayload::Assistant { text, .. } if !text.trim().is_empty()
        )
    })?;
    let has_following_work = nodes[tail + 1..].iter().any(|slot| {
        matches!(
            slot.node.payload,
            NodePayload::Tool { .. } | NodePayload::Reasoning { .. } | NodePayload::Retry { .. }
        )
    });
    if has_following_work { None } else { Some(tail) }
}

fn leading_thought_group(run: &Run, nodes: &[StoredNode]) -> bool {
    let mut thought = false;
    for &index in &run.members {
        match &nodes[index].node.payload {
            NodePayload::Reasoning { .. } => thought = true,
            NodePayload::Notice { .. } | NodePayload::Context { .. } => {}
            _ => return false,
        }
    }
    thought
}

fn finish_turn(
    previous: Option<&Snapshot>,
    draft: &TurnDraft,
    last_turn: bool,
    step_titles: &HashMap<String, StepTitle>,
    entries: &mut Vec<TimelineEntry>,
) -> FinishedTurn {
    let nodes = &draft.nodes;
    let tool_messages: HashSet<String> = nodes
        .iter()
        .filter_map(|slot| match &slot.node.payload {
            NodePayload::Tool { .. } => slot.node.message_id.clone(),
            _ => None,
        })
        .collect();
    let answer = nodes
        .iter()
        .rposition(|slot| {
            matches!(
                &slot.node.payload,
                NodePayload::Assistant { text, .. }
                    if !text.trim().is_empty()
                        && !slot
                            .node
                            .message_id
                            .as_ref()
                            .is_some_and(|id| tool_messages.contains(id))
            )
        })
        .or_else(|| tail_reply(nodes));
    let status = draft.failure.unwrap_or(if !last_turn || draft.idle {
        TurnStatus::Closed
    } else {
        TurnStatus::Open
    });
    let process_keys: Vec<&str> = nodes
        .iter()
        .filter(|slot| slot.node.group_tree == Some(GroupTree::Process))
        .map(|slot| slot.node.key.as_str())
        .collect();
    let has_process = !process_keys.is_empty();
    let process_start = process_keys.first().map(|key| (*key).to_string());
    let answering = status == TurnStatus::Open
        && answer.is_some_and(|index| {
            let slot = &nodes[index];
            let message_id = slot.node.message_id.as_ref();
            message_id
                .is_some_and(|id| !tool_messages.contains(id) && !step_titles.contains_key(id))
                && nodes[index + 1..].iter().all(|slot| {
                    !matches!(
                        slot.node.payload,
                        NodePayload::Assistant { .. }
                            | NodePayload::Tool { .. }
                            | NodePayload::Reasoning { .. }
                    )
                })
        })
        && has_process;
    let foldable = (status == TurnStatus::Closed || answering) && answer.is_some() && has_process;
    let inputs: Vec<usize> = nodes
        .iter()
        .enumerate()
        .filter(|(_, slot)| matches!(slot.node.payload, NodePayload::Input { .. }))
        .map(|(index, _)| index)
        .collect();
    let mut layout = TurnLayout {
        children: Vec::new(),
        wake_keys: Vec::new(),
        runs: Vec::new(),
        splits: HashMap::new(),
        first_input: inputs.first().copied(),
    };
    let mut run: Vec<usize> = Vec::new();
    for (index, slot) in nodes.iter().enumerate() {
        let node = &slot.node;
        if matches!(&node.payload, NodePayload::Notice { wake: Some(_), .. }) {
            flush_run(&mut run, &mut layout, nodes);
            layout.wake_keys.push(node.key.clone());
            continue;
        }
        if matches!(node.payload, NodePayload::Input { .. }) {
            if layout.first_input != Some(index) || index != 0 {
                flush_run(&mut run, &mut layout, nodes);
                layout
                    .splits
                    .insert(node.key.clone(), layout.children.len());
            }
            continue;
        }
        if matches!(node.payload, NodePayload::Assistant { .. }) {
            flush_run(&mut run, &mut layout, nodes);
            layout.children.push(TimelineChild::Node {
                key: node.key.clone(),
            });
            continue;
        }
        if node.group_tree != Some(GroupTree::Process)
            && !matches!(
                node.payload,
                NodePayload::Notice { .. } | NodePayload::Context { .. }
            )
        {
            continue;
        }
        run.push(index);
    }
    flush_run(&mut run, &mut layout, nodes);

    let last_work = nodes
        .iter()
        .rposition(|slot| !matches!(slot.node.payload, NodePayload::Input { .. }))
        .map(|index| index as isize)
        .unwrap_or(-1);
    let mut last_taken_split = -1isize;
    for (index, slot) in nodes.iter().enumerate() {
        if (index as isize) < last_work && matches!(slot.node.payload, NodePayload::Input { .. }) {
            let split = layout
                .splits
                .get(&slot.node.key)
                .map(|value| *value as isize)
                .unwrap_or(-1);
            last_taken_split = last_taken_split.max(split);
        }
    }
    let live_index = layout
        .children
        .iter()
        .rposition(|child| matches!(child, TimelineChild::Group { .. }))
        .map(|index| index as isize)
        .unwrap_or(-1);
    let live_key = if status == TurnStatus::Open
        && live_index >= 0
        && live_index >= last_taken_split
        && layout.children[(live_index as usize + 1)..]
            .iter()
            .all(|child| matches!(child, TimelineChild::Node { .. }))
    {
        match &layout.children[live_index as usize] {
            TimelineChild::Group { key } => Some(key.clone()),
            TimelineChild::Node { .. } => None,
        }
    } else {
        None
    };

    let titles_by_group = resolve_group_titles(&layout, nodes, step_titles);
    let mut finished_groups = Vec::new();
    for item in &layout.runs {
        let closed = live_key.as_deref() != Some(item.key.as_str());
        let title = titles_by_group.get(&item.key).map(String::as_str);
        let next = summarize_group(&item.key, draft.turn, &item.members, nodes, closed, title);
        let group = reuse_group(
            previous.and_then(|snapshot| snapshot.groups.get(&item.key)),
            next,
        );
        finished_groups.push((item.key.clone(), group));
    }

    let leading = nodes.first();
    let opens_with_prompt =
        leading.is_some_and(|slot| matches!(slot.node.payload, NodePayload::Input { .. }));
    if let Some(slot) = leading.filter(|_| opens_with_prompt) {
        entries.push(TimelineEntry::Node {
            key: slot.node.key.clone(),
        });
    }
    for key in &layout.wake_keys {
        entries.push(TimelineEntry::Node { key: key.clone() });
    }
    let steers: &[usize] = if opens_with_prompt && !inputs.is_empty() {
        &inputs[1..]
    } else {
        &inputs[..]
    };
    let taken: Vec<usize> = steers
        .iter()
        .copied()
        .filter(|&index| (index as isize) < last_work)
        .collect();
    let waiting: Vec<usize> = steers
        .iter()
        .copied()
        .filter(|&index| (index as isize) >= last_work)
        .collect();
    let mut laid = 0usize;
    for steer in taken {
        let key = &nodes[steer].node.key;
        let at = layout
            .splits
            .get(key)
            .copied()
            .unwrap_or(layout.children.len());
        let children: &[TimelineChild] = if laid < at {
            &layout.children[laid..at]
        } else {
            &[]
        };
        push_fold(entries, draft.turn, children);
        entries.push(TimelineEntry::Node { key: key.clone() });
        laid = at;
    }
    push_fold(entries, draft.turn, &layout.children[laid..]);
    if let Some(index) = answer {
        entries.push(TimelineEntry::Node {
            key: nodes[index].node.key.clone(),
        });
    }
    for steer in waiting {
        entries.push(TimelineEntry::Node {
            key: nodes[steer].node.key.clone(),
        });
    }
    for slot in nodes {
        if matches!(
            slot.node.payload,
            NodePayload::Error { .. } | NodePayload::Retry { .. }
        ) {
            entries.push(TimelineEntry::Node {
                key: slot.node.key.clone(),
            });
        }
    }

    let elapsed_ms = match (draft.started_at, draft.completed_at) {
        (Some(started), Some(completed)) => Some((completed - started).max(0)),
        _ => None,
    };
    let next_turn = TimelineTurn {
        turn: draft.turn,
        status,
        answer: answer.map(|index| nodes[index].node.key.clone()),
        has_process,
        process_start,
        foldable,
        answering,
        interleaved: inputs.len() > 1,
        started_at: draft.started_at,
        completed_at: draft.completed_at,
        elapsed_ms,
    };
    let turn = reuse_turn(
        previous.and_then(|snapshot| snapshot.turns.get(&draft.turn)),
        next_turn,
    );
    let next_changes = turn_changes(nodes, draft.turn);
    let changes = reuse_changes(
        previous.and_then(|snapshot| snapshot.changes.get(&draft.turn).map(Vec::as_slice)),
        next_changes,
    );
    FinishedTurn {
        groups: finished_groups,
        turn,
        changes,
    }
}

fn resolve_group_titles(
    layout: &TurnLayout,
    nodes: &[StoredNode],
    step_titles: &HashMap<String, StepTitle>,
) -> HashMap<String, String> {
    let mut titles: HashMap<String, String> = HashMap::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut title_steps: Vec<(String, &StepTitle)> = Vec::new();
    for slot in nodes {
        let Some(message_id) = &slot.node.message_id else {
            continue;
        };
        if !seen.insert(message_id.clone()) {
            continue;
        }
        if let Some(step) = step_titles.get(message_id) {
            title_steps.push((message_id.clone(), step));
        }
    }
    for (message_id, step) in title_steps {
        let containing: Vec<usize> = layout
            .runs
            .iter()
            .enumerate()
            .filter(|(_, run)| {
                run.members.iter().any(|&index| {
                    nodes[index].node.message_id.as_deref() == Some(message_id.as_str())
                })
            })
            .map(|(index, _)| index)
            .collect();
        if containing.is_empty() {
            continue;
        }
        let by_leading_thought = containing
            .iter()
            .rev()
            .find(|&&index| leading_thought_group(&layout.runs[index], nodes))
            .copied();
        let target = by_leading_thought.or_else(|| {
            if step.streaming {
                containing
                    .iter()
                    .rev()
                    .find(|&&index| {
                        layout.runs[index].members.iter().any(|&member| {
                            nodes[member].node.group_tree == Some(GroupTree::Process)
                                && matches!(nodes[member].node.payload, NodePayload::Tool { .. })
                        })
                    })
                    .copied()
            } else {
                containing
                    .iter()
                    .rev()
                    .find(|&&index| {
                        layout.runs[index].members.iter().any(|&member| {
                            nodes[member].node.group_tree == Some(GroupTree::Process)
                        })
                    })
                    .copied()
                    .or_else(|| containing.last().copied())
            }
        });
        if let Some(index) = target {
            let key = &layout.runs[index].key;
            if !titles.contains_key(key) {
                titles.insert(key.clone(), step.title.clone());
            }
        }
    }
    titles
}

fn push_fold(entries: &mut Vec<TimelineEntry>, turn: usize, children: &[TimelineChild]) {
    let Some(first) = children.first() else {
        return;
    };
    let key = match first {
        TimelineChild::Group { key } | TimelineChild::Node { key } => key,
    };
    entries.push(TimelineEntry::Fold {
        turn,
        key: format!("fold:{key}"),
        children: children.to_vec(),
    });
}

fn summarize_group(
    key: &str,
    turn: usize,
    members: &[usize],
    nodes: &[StoredNode],
    closed: bool,
    title: Option<&str>,
) -> TimelineGroup {
    let mut counts: HashMap<ProcessActivity, usize> = HashMap::new();
    let mut names: Vec<String> = Vec::new();
    let mut uncategorized: Vec<String> = Vec::new();
    let mut order: Vec<ProcessActivity> = Vec::new();
    let mut running: Option<ProcessActivity> = None;
    let mut running_detail = String::new();
    let mut running_index = -1isize;
    let mut reasoning_streaming = false;
    let mut reasoning_detail = String::new();
    let mut icon: Option<String> = None;
    let mut running_icon: Option<String> = None;
    let mut lead: Option<Shared<ToolPart>> = None;
    let mut running_lead: Option<Shared<ToolPart>> = None;
    for (index, &member) in members.iter().enumerate() {
        let node = &nodes[member].node;
        match &node.payload {
            NodePayload::Reasoning { text, streaming } => {
                if *streaming {
                    reasoning_streaming = true;
                    if let Some(tail) = reasoning_tail(text) {
                        reasoning_detail = tail;
                    }
                }
            }
            NodePayload::Notice { .. } | NodePayload::Context { .. } => {
                if !counts.contains_key(&ProcessActivity::Context) {
                    order.push(ProcessActivity::Context);
                }
                *counts.entry(ProcessActivity::Context).or_insert(0) += 1;
            }
            NodePayload::Tool { tool } => {
                let kind = tool_activity(tool);
                let member_icon = tool_mark(tool);
                let name = tool_label(&tool.name);
                icon = Some(member_icon.clone());
                lead = Some(tool.clone());
                if !names.contains(&name) {
                    names.push(name.clone());
                }
                if kind == ProcessActivity::Tools && !uncategorized.contains(&name) {
                    uncategorized.push(name);
                }
                if !counts.contains_key(&kind) {
                    order.push(kind);
                }
                *counts.entry(kind).or_insert(0) += 1;
                let state = tool.state.status();
                if (state == "running" || state == "streaming") && index as isize >= running_index {
                    running = Some(kind);
                    running_detail = tool_description(tool).unwrap_or_default();
                    running_index = index as isize;
                    running_icon = Some(member_icon);
                    running_lead = Some(tool.clone());
                }
            }
            _ => {}
        }
    }
    let mut ranked: Vec<ActivityCount> = counts
        .into_iter()
        .map(|(kind, count)| ActivityCount { kind, count })
        .collect();
    ranked.sort_by(|left, right| {
        right.count.cmp(&left.count).then_with(|| {
            let left_order = order
                .iter()
                .position(|kind| *kind == left.kind)
                .unwrap_or(usize::MAX);
            let right_order = order
                .iter()
                .position(|kind| *kind == right.kind)
                .unwrap_or(usize::MAX);
            left_order.cmp(&right_order)
        })
    });
    let running_value = if closed { None } else { running };
    let group = TimelineGroup {
        key: key.to_string(),
        turn,
        members: members
            .iter()
            .map(|&index| nodes[index].node.key.clone())
            .collect(),
        items: group_items(key, members, nodes),
        closed,
        title: title.map(ToString::to_string),
        counts: ranked,
        uncategorized,
        running: running_value,
        icon: running_icon.or(icon),
        lead: running_lead.or(lead),
        single: if names.len() == 1 {
            names.first().cloned()
        } else {
            None
        },
        running_detail: if closed {
            String::new()
        } else if running.is_some() {
            running_detail
        } else {
            reasoning_detail
        },
    };
    if closed || running_value.is_some() || !reasoning_streaming {
        return group;
    }
    TimelineGroup {
        running: Some(ProcessActivity::Thinking),
        ..group
    }
}

fn repeat_signature(node: &TimelineNode) -> Option<String> {
    match &node.payload {
        NodePayload::Tool { tool } => Some(format!(
            "{}|{}",
            activity_name(tool_activity(tool)),
            tool_summary(tool)
        )),
        NodePayload::Reasoning { .. } => Some("thinking".to_string()),
        NodePayload::Notice { text, .. } => Some(format!("context|{text}")),
        _ => None,
    }
}

fn activity_of(node: &TimelineNode) -> ProcessActivity {
    match &node.payload {
        NodePayload::Tool { tool } => tool_activity(tool),
        NodePayload::Reasoning { .. } => ProcessActivity::Thinking,
        _ => ProcessActivity::Context,
    }
}

fn activity_name(activity: ProcessActivity) -> &'static str {
    match activity {
        ProcessActivity::Thinking => "thinking",
        ProcessActivity::Read => "read",
        ProcessActivity::ReadImage => "readImage",
        ProcessActivity::Search => "search",
        ProcessActivity::Edit => "edit",
        ProcessActivity::Commands => "commands",
        ProcessActivity::Code => "code",
        ProcessActivity::WebSearch => "webSearch",
        ProcessActivity::WebFetch => "webFetch",
        ProcessActivity::Subagents => "subagents",
        ProcessActivity::Plan => "plan",
        ProcessActivity::Questions => "questions",
        ProcessActivity::Context => "context",
        ProcessActivity::Memory => "memory",
        ProcessActivity::Tools => "tools",
    }
}

fn group_items(group_key: &str, members: &[usize], nodes: &[StoredNode]) -> Vec<GroupItem> {
    struct GroupRun {
        key: String,
        activity: ProcessActivity,
        signature: String,
        members: Vec<String>,
    }
    let mut runs: Vec<GroupRun> = Vec::new();
    for &member in members {
        let node = &nodes[member].node;
        if matches!(node.payload, NodePayload::Assistant { .. }) {
            continue;
        }
        let signature = repeat_signature(node);
        if let Some(signature) = &signature {
            if let Some(last) = runs.last_mut() {
                if last.signature == *signature {
                    last.members.push(node.key.clone());
                    continue;
                }
            }
        }
        runs.push(GroupRun {
            key: format!("repeat:{group_key}:{}", node.key),
            activity: activity_of(node),
            signature: signature.unwrap_or_else(|| node.key.clone()),
            members: vec![node.key.clone()],
        });
    }
    runs.into_iter()
        .map(|run| {
            if run.members.len() == 1 {
                GroupItem::Row {
                    key: run.members[0].clone(),
                }
            } else {
                GroupItem::Repeat {
                    key: run.key,
                    activity: run.activity,
                    members: run.members,
                }
            }
        })
        .collect()
}

fn reasoning_tail(text: &str) -> Option<String> {
    let blocks: Vec<&str> = REASONING_BREAK
        .split(text)
        .filter(|block| !block.trim().is_empty())
        .collect();
    let last = blocks.last()?;
    let line = last.split('\n').find(|line| !line.trim().is_empty())?;
    let stripped = REASONING_HASH.replace(line, "");
    Some(stripped.trim().to_string())
}

/// 回答流中相邻两行之间的垂直间距（像素）。
pub fn flow_gap_px(snapshot: &Snapshot, entries: &[TimelineEntry], index: usize) -> i32 {
    if index == 0 || index >= entries.len() {
        return 0;
    }
    let current = &entries[index];
    let previous = &entries[index - 1];
    if is_node_payload_kind(snapshot, previous, |payload| {
        matches!(payload, NodePayload::Input { .. })
    }) {
        return 26;
    }
    if is_node_payload_kind(snapshot, current, |payload| {
        matches!(payload, NodePayload::Input { .. })
    }) {
        return 24;
    }
    if is_wake_banner(snapshot, current) {
        if is_wake_banner(snapshot, previous) {
            return 24;
        }
        return if ends_in_action_strip(snapshot, previous) {
            0
        } else {
            24
        };
    }
    if is_wake_banner(snapshot, previous) {
        return 24;
    }
    if matches!(current, TimelineEntry::Fold { .. }) {
        return 12;
    }
    if is_response(snapshot, current) || is_response(snapshot, previous) {
        return 16;
    }
    4
}

fn is_node_payload_kind<F: Fn(&NodePayload) -> bool>(
    snapshot: &Snapshot,
    entry: &TimelineEntry,
    predicate: F,
) -> bool {
    let TimelineEntry::Node { key } = entry else {
        return false;
    };
    snapshot
        .nodes
        .get(key)
        .is_some_and(|node| predicate(&node.payload))
}

fn is_response(snapshot: &Snapshot, entry: &TimelineEntry) -> bool {
    is_node_payload_kind(snapshot, entry, |payload| {
        matches!(payload, NodePayload::Assistant { .. })
    })
}

fn ends_in_action_strip(snapshot: &Snapshot, entry: &TimelineEntry) -> bool {
    let TimelineEntry::Node { key } = entry else {
        return false;
    };
    let Some(node) = snapshot.nodes.get(key) else {
        return false;
    };
    if !matches!(node.payload, NodePayload::Assistant { .. }) {
        return false;
    }
    let Some(owner) = snapshot.turns.get(&node.turn) else {
        return false;
    };
    if owner.status != TurnStatus::Closed || owner.answer.as_deref() != Some(node.key.as_str()) {
        return false;
    }
    snapshot
        .changes
        .get(&node.turn)
        .map_or(true, |changes| changes.is_empty())
}

/// 位于折叠块之外、作为片段标题展示的后台任务报告行。
pub fn is_wake_banner(snapshot: &Snapshot, entry: &TimelineEntry) -> bool {
    let TimelineEntry::Node { key } = entry else {
        return false;
    };
    snapshot
        .nodes
        .get(key)
        .is_some_and(|node| matches!(&node.payload, NodePayload::Notice { wake: Some(_), .. }))
}
