// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 会话消息到 `TimelineRow` 的行投影。
//!
//! 对应 `packages/session-ui/src/timeline/projection.ts`：按轮次切分消息、
//! 生成助手分组与错误/重试行，并按稳定键复用上一版行对象。

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::detail::{
    TimelineDetail, TimelinePlacement, detail_placement, timeline_category,
    timeline_notice_placement, timeline_notice_required,
};
use crate::message::{
    AssistantContent, AssistantMessage, IdleMessage, IdleOutcome, ModelRef, SessionError,
    SessionMessageInfo, SessionStatus, SessionStatusKind, ShellMessage, ShellStatus, UserMessage,
};
use crate::row::{AssistantSpacing, PartGroup, PartRef, TimelineRow, TurnDiffStat};
use crate::tool::current_tool_failed;
use crate::turn_phase::{
    StepError, StepReasoning, TurnErrorInfo, TurnPhase, TurnPhaseEvent, TurnPhaseView, TurnRetry,
    error_info, is_interrupted_error, transition_turn_phase, view_turn_phase,
};

static HTML_HEADING: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)<h[1-6][^>]*>([\s\S]*?)</h[1-6]>").unwrap());
static HTML_TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<[^>]+>").unwrap());
static ATX_HEADING: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^\s{0,3}#{1,6}[ \t]+(.+?)(?:[ \t]+#+[ \t]*)?$").unwrap());
static SETEXT_HEADING: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^([^\n]+)\n(?:=+|-+)\s*$").unwrap());
static CLEAN_CODE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"`([^`]+)`").unwrap());
static CLEAN_LINK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\[([^\]]+)\]\([^)]+\)").unwrap());
static CLEAN_MARK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[*_~]+").unwrap());

/// 行投影的结果。
#[derive(Clone, Debug, PartialEq)]
pub struct SessionMessageRows {
    pub active_message_id: Option<String>,
    pub turn_phase_by_id: HashMap<String, TurnPhase>,
    pub rows: Vec<TimelineRow>,
}

/// 助手消息内容片段及其稳定 ID。
#[derive(Clone, Debug)]
pub struct ContentEntry<'a> {
    pub id: String,
    pub content: &'a AssistantContent,
}

/// 用户消息选择的代理与模型。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserSelection {
    pub agent: String,
    pub model: ModelRef,
}

enum Entry {
    Assistant(usize),
    Notice(usize),
    Idle(usize),
    Diff {
        message_index: usize,
        from: String,
        files: Vec<String>,
        stats: Vec<TurnDiffStat>,
    },
}

struct Turn {
    id: String,
    user: Option<usize>,
    shell: Option<usize>,
    entries: Vec<Entry>,
}

struct Execution {
    opener: String,
    turn_index: usize,
    files: HashSet<String>,
    stats: HashMap<String, TurnDiffStat>,
}

/// 把消息窗口投影为时间线行。
pub fn construct_session_message_rows(
    messages: &[SessionMessageInfo],
    show_reasoning: bool,
    status: &SessionStatus,
    pending_input_ids: Option<&HashSet<String>>,
    detail: Option<&TimelineDetail>,
    queued_compaction_ids: &[String],
    turn_diffs: bool,
) -> SessionMessageRows {
    construct_session_message_rows_with(
        messages,
        show_reasoning,
        status,
        pending_input_ids,
        detail,
        queued_compaction_ids,
        turn_diffs,
        renderable,
    )
}

/// 与 [`construct_session_message_rows`] 相同，但允许调用方覆盖片段可见性判断。
pub fn construct_session_message_rows_with<F>(
    messages: &[SessionMessageInfo],
    show_reasoning: bool,
    status: &SessionStatus,
    pending_input_ids: Option<&HashSet<String>>,
    detail: Option<&TimelineDetail>,
    queued_compaction_ids: &[String],
    turn_diffs: bool,
    is_renderable: F,
) -> SessionMessageRows
where
    F: Fn(&AssistantContent, bool, Option<&TimelineDetail>) -> bool,
{
    let mut turns: Vec<Turn> = Vec::new();
    let mut turn_by_user_id: HashSet<String> = HashSet::new();
    let mut leading: Vec<usize> = Vec::new();
    let mut current: Option<usize> = None;
    let mut execution: Option<Execution> = None;

    for (message_index, message) in messages.iter().enumerate() {
        if is_notice(message) {
            if let Some(current_index) = current {
                if background_wake_notice(message, pending_input_ids)
                    && turn_has_work(&turns[current_index])
                {
                    let turn_index = turns.len();
                    turns.push(Turn {
                        id: message.id().to_string(),
                        user: None,
                        shell: None,
                        entries: vec![Entry::Notice(message_index)],
                    });
                    current = Some(turn_index);
                    continue;
                }
                turns[current_index]
                    .entries
                    .push(Entry::Notice(message_index));
            } else {
                leading.push(message_index);
            }
            continue;
        }

        match message {
            SessionMessageInfo::Shell(shell) => {
                let turn_index = turns.len();
                turns.push(Turn {
                    id: shell.base.id.clone(),
                    user: None,
                    shell: Some(message_index),
                    entries: Vec::new(),
                });
                current = Some(turn_index);
            }
            SessionMessageInfo::User(user) => {
                if turn_by_user_id.contains(&user.base.id) {
                    continue;
                }
                let turn_index = turns.len();
                turns.push(Turn {
                    id: user.base.id.clone(),
                    user: Some(message_index),
                    shell: None,
                    entries: Vec::new(),
                });
                turn_by_user_id.insert(user.base.id.clone());
                current = Some(turn_index);
                if !pending_input_ids.is_some_and(|pending| pending.contains(&user.base.id)) {
                    let (opener, files, stats) = match execution.take() {
                        Some(execution) => (execution.opener, execution.files, execution.stats),
                        None => (user.base.id.clone(), HashSet::new(), HashMap::new()),
                    };
                    execution = Some(Execution {
                        opener,
                        turn_index,
                        files,
                        stats,
                    });
                }
            }
            SessionMessageInfo::Idle(idle) => {
                append_idle(message_index, idle, &mut turns, &mut current, messages);
                if turn_diffs {
                    if let Some(active) = execution.as_ref() {
                        if !active.files.is_empty() {
                            let mut files: Vec<String> = active.files.iter().cloned().collect();
                            files.sort();
                            let mut stats: Vec<TurnDiffStat> =
                                active.stats.values().cloned().collect();
                            stats.sort_by(|left, right| left.file.cmp(&right.file));
                            turns[active.turn_index].entries.push(Entry::Diff {
                                message_index,
                                from: active.opener.clone(),
                                files,
                                stats,
                            });
                        }
                    }
                }
                execution = None;
            }
            SessionMessageInfo::Assistant(assistant) => {
                if let Some(active) = execution.as_mut() {
                    if let Some(snapshot) = &assistant.snapshot {
                        if let Some(files) = &snapshot.files {
                            for file in files {
                                active.files.insert(file.clone());
                            }
                        }
                        if let Some(stats) = &snapshot.stats {
                            for stat in stats {
                                active.files.insert(stat.file.clone());
                                let prior = active.stats.get(&stat.file);
                                let additions =
                                    prior.map_or(0, |prior| prior.additions) + stat.additions;
                                let deletions =
                                    prior.map_or(0, |prior| prior.deletions) + stat.deletions;
                                let binary = if stat.binary == Some(true) {
                                    Some(true)
                                } else {
                                    None
                                };
                                active.stats.insert(
                                    stat.file.clone(),
                                    TurnDiffStat {
                                        file: stat.file.clone(),
                                        status: stat.status,
                                        additions,
                                        deletions,
                                        binary,
                                    },
                                );
                            }
                        }
                    }
                }
                let existing = current.and_then(|index| {
                    if turns[index].user.is_some() {
                        Some(index)
                    } else {
                        None
                    }
                });
                if let Some(index) = existing {
                    turns[index].entries.push(Entry::Assistant(message_index));
                    current = Some(index);
                    continue;
                }
                if let Some(index) = current {
                    if turns[index].user.is_none() && turns[index].shell.is_none() {
                        turns[index].entries.push(Entry::Assistant(message_index));
                        continue;
                    }
                }
                let turn_index = turns.len();
                turns.push(Turn {
                    id: assistant.base.id.clone(),
                    user: None,
                    shell: None,
                    entries: vec![Entry::Assistant(message_index)],
                });
                current = Some(turn_index);
            }
            _ => {}
        }
    }

    let active_message_id = turns
        .iter()
        .rev()
        .find(|turn| {
            let pending = pending_input_ids.is_some_and(|pending| pending.contains(&turn.id));
            !pending
                || turn
                    .entries
                    .iter()
                    .any(|entry| matches!(entry, Entry::Idle(_)))
        })
        .map(|turn| turn.id.clone())
        .or_else(|| turns.last().map(|turn| turn.id.clone()));

    let placement = match detail {
        Some(detail) => detail.thinking.placement,
        None => {
            if show_reasoning {
                TimelinePlacement::Separate
            } else {
                TimelinePlacement::Hidden
            }
        }
    };

    let turn_phase_by_id: HashMap<String, TurnPhase> = turns
        .iter()
        .map(|turn| {
            let active = active_message_id.as_deref() == Some(turn.id.as_str());
            (
                turn.id.clone(),
                compute_turn_phase(&turn.entries, active, status, placement, messages),
            )
        })
        .collect();

    let mut commentary: HashSet<(usize, usize)> = HashSet::new();
    if detail.is_some_and(|detail| detail.commentary.placement != TimelinePlacement::Separate) {
        for turn in &turns {
            let idle_phase = TurnPhase::Idle;
            let phase = turn_phase_by_id.get(&turn.id).unwrap_or(&idle_phase);
            let settled = view_turn_phase(phase).settled;
            commentary.extend(turn_commentary(
                &turn.entries,
                messages,
                settled,
                &|content| is_renderable(content, show_reasoning, detail),
            ));
        }
    }

    let render = RenderContext {
        show_reasoning,
        detail,
        commentary,
        is_renderable: &is_renderable,
    };

    let visible_turns: Vec<usize> = if detail.is_some() {
        turns
            .iter()
            .enumerate()
            .filter(|(_, turn)| {
                if turn.user.is_some() {
                    return true;
                }
                if let Some(shell_index) = turn.shell {
                    if let SessionMessageInfo::Shell(shell) = &messages[shell_index] {
                        if detail.is_some_and(|detail| {
                            detail.shell.placement != TimelinePlacement::Hidden
                        }) || shell_failed(shell)
                        {
                            return true;
                        }
                    }
                }
                turn.entries.iter().any(|entry| match entry {
                    Entry::Notice(message_index) => {
                        visible_notice(&messages[*message_index], detail)
                    }
                    Entry::Idle(_) | Entry::Diff { .. } => true,
                    Entry::Assistant(message_index) => match &messages[*message_index] {
                        SessionMessageInfo::Assistant(assistant) => {
                            assistant.error.is_some()
                                || assistant.retry.is_some()
                                || content_entries(assistant).iter().enumerate().any(
                                    |(content_index, entry)| {
                                        render.visible(*message_index, content_index, entry.content)
                                    },
                                )
                        }
                        _ => false,
                    },
                })
            })
            .map(|(index, _)| index)
            .collect()
    } else {
        (0..turns.len()).collect()
    };

    let mut rows: Vec<TimelineRow> = Vec::new();
    for &message_index in &leading {
        let message = &messages[message_index];
        if visible_notice(message, detail) {
            let user_message_id = turns
                .first()
                .map(|turn| turn.id.clone())
                .unwrap_or_else(|| message.id().to_string());
            rows.push(TimelineRow::Notice {
                user_message_id,
                message_id: message.id().to_string(),
            });
        }
    }

    for (visible_index, &turn_index) in visible_turns.iter().enumerate() {
        let turn = &turns[turn_index];
        if let Some(shell_index) = turn.shell {
            let SessionMessageInfo::Shell(shell) = &messages[shell_index] else {
                continue;
            };
            if visible_index > 0 {
                rows.push(TimelineRow::TurnGap {
                    user_message_id: turn.id.clone(),
                });
            }
            let shell_hidden = detail
                .is_some_and(|detail| detail.shell.placement == TimelinePlacement::Hidden)
                && !shell_failed(shell);
            if !shell_hidden {
                rows.push(TimelineRow::Shell {
                    user_message_id: turn.id.clone(),
                    message_id: shell.base.id.clone(),
                });
            }
            for entry in &turn.entries {
                if let Entry::Notice(message_index) = entry {
                    let message = &messages[*message_index];
                    if visible_notice(message, detail) {
                        rows.push(TimelineRow::Notice {
                            user_message_id: turn.id.clone(),
                            message_id: message.id().to_string(),
                        });
                    }
                }
            }
            continue;
        }
        let idle_phase = TurnPhase::Idle;
        let phase = turn_phase_by_id.get(&turn.id).unwrap_or(&idle_phase);
        let turn_rows = construct_message_rows(
            turn.user.is_some(),
            &turn.id,
            &turn.entries,
            visible_index,
            phase,
            &render,
            messages,
        );
        rows.extend(turn_rows);
    }

    let pending_at = rows
        .iter()
        .position(|row| {
            let by_user =
                pending_input_ids.is_some_and(|pending| pending.contains(row.user_message_id()));
            let by_notice = matches!(row, TimelineRow::Notice { .. })
                && row.message_id().is_some_and(|message_id| {
                    pending_input_ids.is_some_and(|pending| pending.contains(message_id))
                });
            by_user || by_notice
        })
        .map(|index| index as isize)
        .unwrap_or(-1);
    let mut extra: Vec<TimelineRow> = Vec::new();
    if status.kind != SessionStatusKind::Idle
        && active_message_id.is_some()
        && (pending_at >= 0 || !queued_compaction_ids.is_empty())
    {
        if let Some(active) = &active_message_id {
            extra.push(TimelineRow::Activity {
                user_message_id: active.clone(),
            });
        }
    }
    for inbox_id in queued_compaction_ids {
        extra.push(TimelineRow::CompactionQueued {
            user_message_id: active_message_id
                .clone()
                .unwrap_or_else(|| inbox_id.clone()),
            inbox_id: inbox_id.clone(),
        });
    }
    let insert_at = if pending_at < 0 {
        rows.len()
    } else {
        pending_at as usize
    };
    if !extra.is_empty() {
        let tail = rows.split_off(insert_at);
        rows.extend(extra);
        rows.extend(tail);
    }

    if let Some(detail) = detail {
        let separate: HashSet<String> = messages
            .iter()
            .filter_map(|message| match message {
                SessionMessageInfo::Compaction(message) => Some(message.base.id.clone()),
                SessionMessageInfo::ModelSwitched(message) => Some(message.base.id.clone()),
                SessionMessageInfo::LocationSwitched(message) => Some(message.base.id.clone()),
                SessionMessageInfo::Synthetic(_) => {
                    if timeline_notice_placement(message, detail) == TimelinePlacement::Separate {
                        Some(message.id().to_string())
                    } else {
                        None
                    }
                }
                _ => None,
            })
            .collect();
        rows = group_messages(rows, detail, &separate);
    }

    SessionMessageRows {
        active_message_id,
        turn_phase_by_id,
        rows,
    }
}

fn is_notice(message: &SessionMessageInfo) -> bool {
    match message {
        SessionMessageInfo::User(_)
        | SessionMessageInfo::Assistant(_)
        | SessionMessageInfo::Shell(_)
        | SessionMessageInfo::Idle(_) => false,
        SessionMessageInfo::Synthetic(synthetic) => {
            synthetic
                .description
                .as_deref()
                .map(str::trim)
                .is_some_and(|value| !value.is_empty())
                || timeline_notice_required(message)
        }
        _ => true,
    }
}

fn background_wake_notice(
    message: &SessionMessageInfo,
    pending_input_ids: Option<&HashSet<String>>,
) -> bool {
    let SessionMessageInfo::Synthetic(synthetic) = message else {
        return false;
    };
    if pending_input_ids.is_some_and(|pending| pending.contains(&synthetic.base.id)) {
        return false;
    }
    matches!(
        synthetic
            .base
            .metadata
            .as_ref()
            .and_then(|metadata| metadata.get("source"))
            .and_then(Value::as_str),
        Some("shell") | Some("subagent")
    )
}

fn turn_has_work(turn: &Turn) -> bool {
    turn.entries
        .iter()
        .any(|entry| !matches!(entry, Entry::Notice(_)))
}

fn append_idle(
    message_index: usize,
    idle: &IdleMessage,
    turns: &mut Vec<Turn>,
    current: &mut Option<usize>,
    messages: &[SessionMessageInfo],
) {
    if idle.outcome != IdleOutcome::Failed || idle.error.is_none() {
        return;
    }
    if let Some(current_index) = *current {
        if let Some(Entry::Notice(notice_index)) = turns[current_index].entries.last() {
            if let SessionMessageInfo::Compaction(compaction) = &messages[*notice_index] {
                if compaction.status == crate::message::CompactionStatus::Failed
                    && !compaction.error.as_ref().is_some_and(is_interrupted_error)
                {
                    return;
                }
            }
        }
        let last_step = turns[current_index]
            .entries
            .iter()
            .rev()
            .find(|entry| matches!(entry, Entry::Assistant(_) | Entry::Idle(_)));
        if let Some(Entry::Assistant(assistant_index)) = last_step {
            if let SessionMessageInfo::Assistant(assistant) = &messages[*assistant_index] {
                if assistant
                    .error
                    .as_ref()
                    .is_some_and(|error| !is_interrupted_error(error))
                {
                    return;
                }
            }
        }
        if turns[current_index].shell.is_none() {
            turns[current_index]
                .entries
                .push(Entry::Idle(message_index));
            return;
        }
    }
    let turn_index = turns.len();
    turns.push(Turn {
        id: idle.base.id.clone(),
        user: None,
        shell: None,
        entries: vec![Entry::Idle(message_index)],
    });
    *current = Some(turn_index);
}

fn shell_failed(message: &ShellMessage) -> bool {
    message.status == ShellStatus::Timeout
        || (message.status == ShellStatus::Exited && message.exit.is_some_and(|exit| exit != 0.0))
}

/// 判断片段是否可见或可渲染，默认实现。
pub fn renderable(
    content: &AssistantContent,
    show_reasoning: bool,
    detail: Option<&TimelineDetail>,
) -> bool {
    match content {
        AssistantContent::Text { text, .. } => !text.trim().is_empty(),
        AssistantContent::Reasoning { text, .. } => {
            (detail.map_or(show_reasoning, |detail| {
                detail.thinking.placement != TimelinePlacement::Hidden
            })) && !text.trim().is_empty()
        }
        AssistantContent::Tool(tool) => {
            if let Some(detail) = detail {
                if timeline_category(content) == Some("shell")
                    && detail.shell.placement == TimelinePlacement::Hidden
                {
                    return false;
                }
                if current_tool_failed(tool) {
                    return true;
                }
            }
            if tool.name == "todowrite" {
                return false;
            }
            if tool.name == "question" {
                return tool.state.status() != "streaming" && tool.state.status() != "running";
            }
            if let Some(detail) = detail {
                if let Some(category) = timeline_category(content) {
                    if detail_placement(detail, category) == TimelinePlacement::Hidden {
                        return false;
                    }
                }
            }
            true
        }
    }
}

fn visible_notice(message: &SessionMessageInfo, detail: Option<&TimelineDetail>) -> bool {
    detail.is_none_or(|detail| {
        timeline_notice_placement(message, detail) != TimelinePlacement::Hidden
    })
}

fn turn_commentary<F>(
    entries: &[Entry],
    messages: &[SessionMessageInfo],
    settled: bool,
    visible: &F,
) -> HashSet<(usize, usize)>
where
    F: Fn(&AssistantContent) -> bool,
{
    let mut contents: Vec<(usize, usize)> = Vec::new();
    for entry in entries {
        if let Entry::Assistant(message_index) = entry {
            if let SessionMessageInfo::Assistant(assistant) = &messages[*message_index] {
                for content_index in 0..assistant.content.len() {
                    contents.push((*message_index, content_index));
                }
            }
        }
    }
    let last_tool = contents
        .iter()
        .rposition(|&(message_index, content_index)| {
            matches!(
                message_content(messages, message_index, content_index),
                Some(AssistantContent::Tool(_))
            )
        })
        .map(|index| index as isize)
        .unwrap_or(-1);
    let commentary: HashSet<(usize, usize)> = contents
        .iter()
        .enumerate()
        .filter_map(|(index, &id)| {
            let Some(AssistantContent::Text { native, .. }) = message_content(messages, id.0, id.1)
            else {
                return None;
            };
            let phase = native_phase(native.as_ref());
            let is_commentary = phase == Some("commentary")
                || (phase != Some("final_answer") && (index as isize) < last_tool);
            is_commentary.then_some(id)
        })
        .collect();
    let texts: Vec<(usize, usize)> = contents
        .iter()
        .copied()
        .filter(|&(message_index, content_index)| {
            matches!(
                message_content(messages, message_index, content_index),
                Some(AssistantContent::Text { .. })
            ) && message_content(messages, message_index, content_index)
                .is_some_and(|content| visible(content))
        })
        .collect();
    if !settled || texts.iter().any(|id| !commentary.contains(id)) {
        return commentary;
    }
    let Some(last_text) = texts.last().copied() else {
        return commentary;
    };
    commentary
        .into_iter()
        .filter(|id| *id != last_text)
        .collect()
}

fn native_phase(native: Option<&Value>) -> Option<&str> {
    native?.get("phase")?.as_str()
}

fn message_content(
    messages: &[SessionMessageInfo],
    message_index: usize,
    content_index: usize,
) -> Option<&AssistantContent> {
    let SessionMessageInfo::Assistant(assistant) = &messages[message_index] else {
        return None;
    };
    assistant.content.get(content_index)
}

fn compute_turn_phase(
    entries: &[Entry],
    active: bool,
    status: &SessionStatus,
    placement: TimelinePlacement,
    messages: &[SessionMessageInfo],
) -> TurnPhase {
    let mut phase = transition_turn_phase(
        &TurnPhase::Idle,
        &TurnPhaseEvent::Started {
            live: active && status.kind != SessionStatusKind::Idle,
        },
    );
    for entry in entries {
        match entry {
            Entry::Idle(message_index) => {
                let error = match &messages[*message_index] {
                    SessionMessageInfo::Idle(idle) => {
                        error_info_for(idle.error.as_ref(), &idle.base.time)
                    }
                    _ => TurnErrorInfo {
                        text: String::new(),
                        kind: None,
                        reset_at: None,
                    },
                };
                phase = transition_turn_phase(&phase, &TurnPhaseEvent::IdleFailed { error });
            }
            Entry::Assistant(message_index) => {
                if let SessionMessageInfo::Assistant(assistant) = &messages[*message_index] {
                    let event = step_event(assistant, active, status, placement);
                    phase = transition_turn_phase(&phase, &event);
                }
            }
            _ => {}
        }
    }
    phase
}

fn error_info_for(
    error: Option<&SessionError>,
    time: &crate::message::MessageTime,
) -> TurnErrorInfo {
    match error {
        Some(error) => error_info(error, time),
        None => TurnErrorInfo {
            text: String::new(),
            kind: None,
            reset_at: None,
        },
    }
}

fn step_event(
    message: &AssistantMessage,
    active: bool,
    status: &SessionStatus,
    placement: TimelinePlacement,
) -> TurnPhaseEvent {
    let completed = message.base.time.completed.is_some();
    let last = if !completed && active {
        let entries = content_entries(message);
        entries
            .last()
            .map(|entry| (entry.id.clone(), entry.content))
    } else {
        None
    };
    let reasoning = match last {
        Some((id, AssistantContent::Reasoning { time, .. }))
            if time.as_ref().and_then(|time| time.completed).is_none() =>
        {
            Some(StepReasoning {
                reference: PartRef {
                    message_id: message.base.id.clone(),
                    part_id: id,
                },
                placement,
            })
        }
        _ => None,
    };
    let retry = message.retry.as_ref().map(|retry| TurnRetry {
        attempt: retry.attempt,
        message: retry.error.message.clone(),
        next: retry.at,
    });
    let error = match &message.error {
        None => None,
        Some(error) if is_interrupted_error(error) => Some(StepError::Interrupted),
        Some(error) => Some(StepError::Failed(error_info(error, &message.base.time))),
    };
    TurnPhaseEvent::Step {
        active,
        session: status.kind,
        completed,
        reasoning,
        retry,
        error,
    }
}

fn content_entries(message: &AssistantMessage) -> Vec<ContentEntry<'_>> {
    let mut text_ordinal = 0u32;
    let mut reasoning_ordinal = 0u32;
    message
        .content
        .iter()
        .map(|content| {
            let id = match content {
                AssistantContent::Tool(tool) => tool.id.clone(),
                AssistantContent::Text { .. } => {
                    let id = format!("{}:text:{text_ordinal}", message.base.id);
                    text_ordinal += 1;
                    id
                }
                AssistantContent::Reasoning { .. } => {
                    let id = format!("{}:reasoning:{reasoning_ordinal}", message.base.id);
                    reasoning_ordinal += 1;
                    id
                }
            };
            ContentEntry { id, content }
        })
        .collect()
}

/// 查找消息中指定 ID 的内容片段。
pub fn resolve_content<'a>(
    message: Option<&'a SessionMessageInfo>,
    part_id: &str,
) -> Option<&'a AssistantContent> {
    let Some(SessionMessageInfo::Assistant(assistant)) = message else {
        return None;
    };
    content_entries(assistant)
        .into_iter()
        .find(|entry| entry.id == part_id)
        .map(|entry| entry.content)
}

struct RenderContext<'a, F> {
    show_reasoning: bool,
    detail: Option<&'a TimelineDetail>,
    commentary: HashSet<(usize, usize)>,
    is_renderable: &'a F,
}

impl<'a, F> RenderContext<'a, F>
where
    F: Fn(&AssistantContent, bool, Option<&TimelineDetail>) -> bool,
{
    fn renderable(&self, content: &AssistantContent) -> bool {
        (self.is_renderable)(content, self.show_reasoning, self.detail)
    }

    fn visible(
        &self,
        message_index: usize,
        content_index: usize,
        content: &AssistantContent,
    ) -> bool {
        let hidden_commentary = self
            .detail
            .is_some_and(|detail| detail.commentary.placement == TimelinePlacement::Hidden)
            && self.commentary.contains(&(message_index, content_index));
        !hidden_commentary && self.renderable(content)
    }
}

struct ContentItem<'a> {
    message_id: String,
    part_id: String,
    content: &'a AssistantContent,
    message_index: usize,
    content_index: usize,
    segment_index: usize,
}

struct SegmentContext<'r, 'a, F> {
    messages: &'r [SessionMessageInfo],
    turn_id: &'r str,
    render: &'r RenderContext<'a, F>,
    view: &'r TurnPhaseView,
    thinking: Option<&'r PartRef>,
    last_assistant: Option<usize>,
    last_step_is_assistant: bool,
    compaction: bool,
}

fn construct_message_rows<F>(
    has_user: bool,
    turn_id: &str,
    entries: &[Entry],
    index: usize,
    phase: &TurnPhase,
    render: &RenderContext<'_, F>,
    messages: &[SessionMessageInfo],
) -> Vec<TimelineRow>
where
    F: Fn(&AssistantContent, bool, Option<&TimelineDetail>) -> bool,
{
    let last_assistant = entries.iter().rev().find_map(|entry| {
        if let Entry::Assistant(message_index) = entry {
            Some(*message_index)
        } else {
            None
        }
    });
    let last_step_index = entries
        .iter()
        .rposition(|entry| matches!(entry, Entry::Assistant(_) | Entry::Idle(_)));
    let last_step_is_assistant =
        last_step_index.is_some_and(|index| matches!(entries[index], Entry::Assistant(_)));
    let compaction = entries.iter().any(|entry| {
        if let Entry::Notice(message_index) = entry {
            matches!(&messages[*message_index], SessionMessageInfo::Compaction(_))
        } else {
            false
        }
    });
    let view = view_turn_phase(phase);
    let thinking = view.separate_thinking_ref.clone();
    let mut rows: Vec<TimelineRow> = Vec::new();
    if index > 0 {
        rows.push(TimelineRow::TurnGap {
            user_message_id: turn_id.to_string(),
        });
    }
    if has_user {
        rows.push(TimelineRow::UserMessage {
            user_message_id: turn_id.to_string(),
        });
    }
    let segment = SegmentContext {
        messages,
        turn_id,
        render,
        view: &view,
        thinking: thinking.as_ref(),
        last_assistant,
        last_step_is_assistant,
        compaction,
    };
    let mut assistant_segment: Vec<usize> = Vec::new();
    let mut assistant_group_index = 0usize;
    let mut previous_assistant_tool = false;
    for (entry_index, entry) in entries.iter().enumerate() {
        match entry {
            Entry::Assistant(message_index) => {
                assistant_segment.push(*message_index);
            }
            Entry::Idle(_) => {
                append_assistant_segment(
                    &segment,
                    &assistant_segment,
                    &mut rows,
                    &mut assistant_group_index,
                    &mut previous_assistant_tool,
                );
                assistant_segment.clear();
                if Some(entry_index) == last_step_index {
                    if let Some(error) = &view.error {
                        rows.push(TimelineRow::Error {
                            user_message_id: turn_id.to_string(),
                            text: error.text.clone(),
                            kind: error.kind,
                            reset_at: error.reset_at,
                        });
                    }
                }
            }
            Entry::Diff {
                message_index,
                from,
                files,
                stats,
            } => {
                append_assistant_segment(
                    &segment,
                    &assistant_segment,
                    &mut rows,
                    &mut assistant_group_index,
                    &mut previous_assistant_tool,
                );
                assistant_segment.clear();
                rows.push(TimelineRow::TurnDiff {
                    user_message_id: turn_id.to_string(),
                    message_id: messages[*message_index].id().to_string(),
                    from: from.clone(),
                    files: files.clone(),
                    stats: stats.clone(),
                });
            }
            Entry::Notice(message_index) => {
                let message = &messages[*message_index];
                if render.detail.is_some_and(|detail| {
                    timeline_notice_placement(message, detail) == TimelinePlacement::Hidden
                }) {
                    continue;
                }
                append_assistant_segment(
                    &segment,
                    &assistant_segment,
                    &mut rows,
                    &mut assistant_group_index,
                    &mut previous_assistant_tool,
                );
                assistant_segment.clear();
                rows.push(TimelineRow::Notice {
                    user_message_id: turn_id.to_string(),
                    message_id: message.id().to_string(),
                });
            }
        }
    }
    append_assistant_segment(
        &segment,
        &assistant_segment,
        &mut rows,
        &mut assistant_group_index,
        &mut previous_assistant_tool,
    );
    rows
}

fn append_assistant_segment<F>(
    context: &SegmentContext<'_, '_, F>,
    segment: &[usize],
    rows: &mut Vec<TimelineRow>,
    assistant_group_index: &mut usize,
    previous_assistant_tool: &mut bool,
) where
    F: Fn(&AssistantContent, bool, Option<&TimelineDetail>) -> bool,
{
    let mut items: Vec<ContentItem<'_>> = Vec::new();
    for (segment_index, &message_index) in segment.iter().enumerate() {
        let SessionMessageInfo::Assistant(assistant) = &context.messages[message_index] else {
            continue;
        };
        for (content_index, entry) in content_entries(assistant).into_iter().enumerate() {
            if !context
                .render
                .visible(message_index, content_index, entry.content)
            {
                continue;
            }
            if let Some(thinking) = context.thinking {
                if thinking.message_id == assistant.base.id && thinking.part_id == entry.id {
                    continue;
                }
            }
            items.push(ContentItem {
                message_id: assistant.base.id.clone(),
                part_id: entry.id,
                content: entry.content,
                message_index,
                content_index,
                segment_index,
            });
        }
    }
    let interrupted_at = segment.iter().position(|&message_index| {
        matches!(
            &context.messages[message_index],
            SessionMessageInfo::Assistant(assistant)
                if assistant
                    .error
                    .as_ref()
                    .is_some_and(is_interrupted_error)
        )
    });
    let before: Vec<&ContentItem<'_>> = items
        .iter()
        .filter(|item| interrupted_at.map_or(true, |at| item.segment_index <= at))
        .collect();
    append_group_rows(
        context.render,
        &before,
        context.turn_id,
        rows,
        assistant_group_index,
        previous_assistant_tool,
    );
    if let Some(at) = interrupted_at {
        let notices_hidden = context
            .render
            .detail
            .is_some_and(|detail| detail.notices.placement == TimelinePlacement::Hidden);
        if !context.compaction && !notices_hidden {
            rows.push(TimelineRow::TurnDivider {
                user_message_id: context.turn_id.to_string(),
            });
        }
        let after: Vec<&ContentItem<'_>> = items
            .iter()
            .filter(|item| item.segment_index > at)
            .collect();
        append_group_rows(
            context.render,
            &after,
            context.turn_id,
            rows,
            assistant_group_index,
            previous_assistant_tool,
        );
    }
    if segment.last().copied() != context.last_assistant {
        return;
    }
    if let Some(thinking) = context.thinking {
        rows.push(TimelineRow::Thinking {
            user_message_id: context.turn_id.to_string(),
            reference: thinking.clone(),
        });
    }
    if !context.last_step_is_assistant {
        return;
    }
    if let Some(retry) = &context.view.retry {
        rows.push(TimelineRow::Retry {
            user_message_id: context.turn_id.to_string(),
            attempt: retry.attempt,
            message: retry.message.clone(),
            next: retry.next,
        });
    }
    if let Some(error) = &context.view.error {
        rows.push(TimelineRow::Error {
            user_message_id: context.turn_id.to_string(),
            text: error.text.clone(),
            kind: error.kind,
            reset_at: error.reset_at,
        });
    }
}

fn append_group_rows<F>(
    render: &RenderContext<'_, F>,
    items: &[&ContentItem<'_>],
    turn_id: &str,
    rows: &mut Vec<TimelineRow>,
    assistant_group_index: &mut usize,
    previous_assistant_tool: &mut bool,
) where
    F: Fn(&AssistantContent, bool, Option<&TimelineDetail>) -> bool,
{
    let groups = group_content(render, items);
    let mut offset = 0usize;
    for group in groups {
        let tool = group.kind() != "part"
            || items.get(offset).map_or(true, |item| {
                !matches!(item.content, AssistantContent::Text { .. })
            });
        offset += match &group {
            PartGroup::Part { .. } => 1,
            PartGroup::Commands { refs, .. } | PartGroup::Context { refs, .. } => refs.len(),
        };
        let spacing = if *assistant_group_index > 0 {
            Some(if *previous_assistant_tool && tool {
                AssistantSpacing::Tool
            } else {
                AssistantSpacing::Content
            })
        } else {
            None
        };
        rows.push(TimelineRow::AssistantPart {
            user_message_id: turn_id.to_string(),
            group,
            previous_assistant_part: *assistant_group_index > 0,
            spacing,
        });
        *assistant_group_index += 1;
        *previous_assistant_tool = tool;
    }
}

struct AdjacentGroup {
    kind: &'static str,
    refs: Vec<PartRef>,
    tools: bool,
}

fn group_content<F>(render: &RenderContext<'_, F>, items: &[&ContentItem<'_>]) -> Vec<PartGroup>
where
    F: Fn(&AssistantContent, bool, Option<&TimelineDetail>) -> bool,
{
    let mut groups: Vec<PartGroup> = Vec::new();
    let mut adjacent: Option<AdjacentGroup> = None;
    let flush = |adjacent: &mut Option<AdjacentGroup>,
                 groups: &mut Vec<PartGroup>,
                 detail: Option<&TimelineDetail>| {
        let Some(current) = adjacent.take() else {
            return;
        };
        let Some(first) = current.refs.first() else {
            return;
        };
        if !current.tools && detail.is_none() {
            for reference in current.refs {
                let key = format!("part:{}:{}", reference.message_id, reference.part_id);
                groups.push(PartGroup::Part { key, reference });
            }
            return;
        }
        let key = if current.kind == "commands" {
            format!("commands:{}:{}", first.message_id, first.part_id)
        } else {
            format!("context:{}:{}", first.message_id, first.part_id)
        };
        if current.kind == "commands" {
            groups.push(PartGroup::Commands {
                key,
                refs: current.refs,
            });
        } else {
            groups.push(PartGroup::Context {
                key,
                refs: current.refs,
            });
        }
    };
    for item in items {
        let has_context_group = adjacent
            .as_ref()
            .is_some_and(|group| group.kind == "context" && group.tools);
        let kind = content_group_type(render, item, has_context_group);
        if let Some(kind) = kind {
            if adjacent.as_ref().map(|group| group.kind) != Some(kind) {
                flush(&mut adjacent, &mut groups, render.detail);
            }
            let group = adjacent.get_or_insert_with(|| AdjacentGroup {
                kind,
                refs: Vec::new(),
                tools: false,
            });
            if matches!(item.content, AssistantContent::Tool(_)) {
                group.tools = true;
            }
            group.refs.push(PartRef {
                message_id: item.message_id.clone(),
                part_id: item.part_id.clone(),
            });
            continue;
        }
        flush(&mut adjacent, &mut groups, render.detail);
        let key = format!("part:{}:{}", item.message_id, item.part_id);
        groups.push(PartGroup::Part {
            key,
            reference: PartRef {
                message_id: item.message_id.clone(),
                part_id: item.part_id.clone(),
            },
        });
    }
    flush(&mut adjacent, &mut groups, render.detail);
    groups
}

fn content_group_type<F>(
    render: &RenderContext<'_, F>,
    item: &ContentItem<'_>,
    has_context_group: bool,
) -> Option<&'static str>
where
    F: Fn(&AssistantContent, bool, Option<&TimelineDetail>) -> bool,
{
    match item.content {
        AssistantContent::Tool(tool) => tool_group_type(render, item, tool, has_context_group),
        AssistantContent::Text { .. } => {
            if render
                .commentary
                .contains(&(item.message_index, item.content_index))
            {
                Some("context")
            } else {
                None
            }
        }
        AssistantContent::Reasoning { .. } => {
            if render
                .detail
                .is_some_and(|detail| detail.thinking.placement != TimelinePlacement::Grouped)
            {
                None
            } else {
                Some("context")
            }
        }
    }
}

fn command_family(name: &str) -> bool {
    matches!(
        name,
        "read" | "list" | "glob" | "grep" | "websearch" | "webfetch"
    )
}

fn tool_group_type<F>(
    render: &RenderContext<'_, F>,
    item: &ContentItem<'_>,
    tool: &crate::message::ToolPart,
    has_context_group: bool,
) -> Option<&'static str>
where
    F: Fn(&AssistantContent, bool, Option<&TimelineDetail>) -> bool,
{
    let category = timeline_category(item.content)?;
    if category == "shell" || category == "edit" || command_family(&tool.name) {
        if render
            .detail
            .is_some_and(|detail| detail_placement(detail, category) == TimelinePlacement::Hidden)
        {
            return None;
        }
        if category == "shell" || !current_tool_failed(tool) {
            return Some("commands");
        }
    }
    if let Some(detail) = render.detail {
        if tool.name == "question" && !current_tool_failed(tool) {
            return None;
        }
        return if detail_placement(detail, category) == TimelinePlacement::Grouped {
            Some("context")
        } else {
            None
        };
    }
    if tool.name == "question" {
        return None;
    }
    if tool.state.status() == "error" {
        return Some("context");
    }
    let active = tool.state.status() != "completed"
        || tool
            .state
            .metadata()
            .and_then(|metadata| metadata.get("status"))
            .and_then(Value::as_str)
            == Some("running");
    if !has_context_group && active && tool.name == "subagent" {
        return None;
    }
    Some("context")
}

fn group_messages(
    rows: Vec<TimelineRow>,
    detail: &TimelineDetail,
    separate: &HashSet<String>,
) -> Vec<TimelineRow> {
    let mut result: Vec<TimelineRow> = Vec::new();
    for row in rows {
        let above_is_assistant_part = {
            let len = result.len();
            let above = if matches!(result.last(), Some(TimelineRow::Activity { .. })) {
                if len >= 2 {
                    Some(&result[len - 2])
                } else {
                    None
                }
            } else {
                result.last()
            };
            matches!(above, Some(TimelineRow::AssistantPart { .. }))
        };
        let above_is_error = {
            let len = result.len();
            let above = if matches!(result.last(), Some(TimelineRow::Activity { .. })) {
                if len >= 2 {
                    Some(&result[len - 2])
                } else {
                    None
                }
            } else {
                result.last()
            };
            matches!(above, Some(TimelineRow::Error { .. }))
        };
        let previous = result.last();
        let grouped = match &row {
            TimelineRow::Notice { message_id, .. } => {
                detail.notices.placement == TimelinePlacement::Grouped
                    && !separate.contains(message_id)
            }
            TimelineRow::Shell { message_id, .. } => {
                detail.shell.placement == TimelinePlacement::Grouped
                    && !separate.contains(message_id)
            }
            _ => false,
        };
        let current = if grouped {
            let (user_message_id, message_id) = match row {
                TimelineRow::Notice {
                    user_message_id,
                    message_id,
                }
                | TimelineRow::Shell {
                    user_message_id,
                    message_id,
                } => (user_message_id, message_id),
                _ => unreachable!(),
            };
            TimelineRow::AssistantPart {
                user_message_id,
                group: PartGroup::Context {
                    key: format!("message:{message_id}"),
                    refs: vec![PartRef {
                        message_id: message_id.clone(),
                        part_id: message_id,
                    }],
                },
                previous_assistant_part: above_is_assistant_part,
                spacing: if above_is_assistant_part || above_is_error {
                    Some(AssistantSpacing::Tool)
                } else {
                    None
                },
            }
        } else {
            row
        };
        let merged = match (previous, &current) {
            (
                Some(TimelineRow::AssistantPart {
                    user_message_id: previous_user_id,
                    group:
                        PartGroup::Context {
                            key: previous_key,
                            refs: previous_refs,
                        },
                    previous_assistant_part: previous_previous,
                    spacing: previous_spacing,
                }),
                TimelineRow::AssistantPart {
                    user_message_id: current_user_id,
                    group:
                        PartGroup::Context {
                            refs: current_refs, ..
                        },
                    ..
                },
            ) if previous_user_id == current_user_id => {
                let mut refs = previous_refs.clone();
                refs.extend(current_refs.iter().cloned());
                Some(TimelineRow::AssistantPart {
                    user_message_id: previous_user_id.clone(),
                    group: PartGroup::Context {
                        key: previous_key.clone(),
                        refs,
                    },
                    previous_assistant_part: *previous_previous,
                    spacing: *previous_spacing,
                })
            }
            _ => None,
        };
        if let Some(merged) = merged {
            let len = result.len();
            result[len - 1] = merged;
            continue;
        }
        result.push(current);
    }
    result
}

fn group_part_key(reference: &PartRef) -> String {
    format!("{}:{}", reference.message_id, reference.part_id)
}

struct PriorGroup {
    index: usize,
    row: TimelineRow,
}

/// 按稳定键复用上一版的行对象。
pub fn reuse_timeline_rows(
    previous: Option<&[TimelineRow]>,
    rows: Vec<TimelineRow>,
) -> Vec<TimelineRow> {
    let Some(previous) = previous.filter(|rows| !rows.is_empty()) else {
        return rows;
    };
    let mut by_key: HashMap<String, TimelineRow> = HashMap::new();
    let mut group_by_part: HashMap<String, PriorGroup> = HashMap::new();
    for (index, row) in previous.iter().enumerate() {
        by_key.insert(row.key(), row.clone());
        if let TimelineRow::AssistantPart { group, .. } = row {
            if group.kind() == "part" {
                continue;
            }
            if let PartGroup::Commands { refs, .. } | PartGroup::Context { refs, .. } = group {
                for reference in refs {
                    group_by_part.insert(
                        group_part_key(reference),
                        PriorGroup {
                            index,
                            row: row.clone(),
                        },
                    );
                }
            }
        }
    }
    let mut reserved: HashMap<String, usize> = HashMap::new();
    for (index, row) in rows.iter().enumerate() {
        if let TimelineRow::AssistantPart { group, .. } = row {
            if group.kind() == "part" {
                continue;
            }
            let key = row.key();
            if by_key.contains_key(&key) && !reserved.contains_key(&key) {
                reserved.insert(key, index);
            }
        }
    }
    let mut claimed: HashSet<String> = HashSet::new();
    let mut next: Vec<TimelineRow> = Vec::with_capacity(rows.len());
    for (index, input) in rows.into_iter().enumerate() {
        let row = stabilize_group_key(&group_by_part, &reserved, input, index, &mut claimed);
        let key = row.key();
        match by_key.get(&key) {
            Some(existing) if TimelineRow::equals(existing, &row) => {
                next.push(existing.clone());
            }
            _ => next.push(row),
        }
    }
    if previous.len() == next.len()
        && previous
            .iter()
            .zip(next.iter())
            .all(|(left, right)| left == right)
    {
        return previous.to_vec();
    }
    next
}

fn stabilize_group_key(
    group_by_part: &HashMap<String, PriorGroup>,
    reserved: &HashMap<String, usize>,
    row: TimelineRow,
    row_index: usize,
    claimed: &mut HashSet<String>,
) -> TimelineRow {
    let TimelineRow::AssistantPart {
        user_message_id,
        group,
        previous_assistant_part,
        spacing,
    } = row
    else {
        return row;
    };
    let rebuild = |group: PartGroup| TimelineRow::AssistantPart {
        user_message_id: user_message_id.clone(),
        group,
        previous_assistant_part,
        spacing,
    };
    if group.kind() == "part" {
        return rebuild(group);
    }
    let refs = match &group {
        PartGroup::Commands { refs, .. } | PartGroup::Context { refs, .. } => refs,
        PartGroup::Part { .. } => return rebuild(group),
    };
    let mut existing: Option<&PriorGroup> = None;
    for reference in refs {
        let Some(candidate) = group_by_part.get(&group_part_key(reference)) else {
            continue;
        };
        let key = candidate.row.key();
        if claimed.contains(&key) {
            continue;
        }
        if let Some(&owner) = reserved.get(&key) {
            if owner != row_index {
                continue;
            }
        }
        match existing {
            None => existing = Some(candidate),
            Some(current) if candidate.index < current.index => {
                existing = Some(candidate);
            }
            _ => {}
        }
    }
    let Some(existing) = existing else {
        return rebuild(group);
    };
    let existing_row_key = existing.row.key();
    let existing_group_key = match &existing.row {
        TimelineRow::AssistantPart { group, .. } => group.key().to_string(),
        _ => existing_row_key.clone(),
    };
    claimed.insert(existing_row_key);
    if group.key() == existing_group_key {
        return rebuild(group);
    }
    let new_group = match group {
        PartGroup::Part { key, reference } => PartGroup::Part { key, reference },
        PartGroup::Commands { refs, .. } => PartGroup::Commands {
            key: existing_group_key,
            refs,
        },
        PartGroup::Context { refs, .. } => PartGroup::Context {
            key: existing_group_key,
            refs,
        },
    };
    rebuild(new_group)
}

fn local_selection(message: &UserMessage) -> (Option<String>, Option<ModelRef>) {
    let Some(metadata) = message.base.metadata.as_ref() else {
        return (None, None);
    };
    let agent = metadata
        .get("agent")
        .and_then(Value::as_str)
        .map(ToString::to_string);
    let model = metadata
        .get("model")
        .and_then(Value::as_object)
        .and_then(|model| {
            let provider_id = model.get("providerID")?.as_str()?;
            let id = model.get("id").and_then(Value::as_str);
            let model_id = model.get("modelID").and_then(Value::as_str);
            let chosen = id.or(model_id).filter(|value| !value.is_empty())?;
            let variant = model
                .get("variant")
                .and_then(Value::as_str)
                .map(ToString::to_string);
            Some(ModelRef {
                id: chosen.to_string(),
                provider_id: provider_id.to_string(),
                variant,
            })
        });
    (agent, model)
}

/// 为每条用户消息解析当时的代理与模型选择。
pub fn index_user_context(messages: &[SessionMessageInfo]) -> HashMap<String, UserSelection> {
    let mut result: HashMap<String, UserSelection> = HashMap::new();
    let mut agent = String::new();
    let mut model = ModelRef {
        id: String::new(),
        provider_id: String::new(),
        variant: None,
    };
    let mut user_id: Option<String> = None;
    for message in messages {
        match message {
            SessionMessageInfo::AgentSwitched(message) => {
                agent = message.agent.clone();
            }
            SessionMessageInfo::ModelSwitched(message) => {
                model = message.model.clone();
            }
            SessionMessageInfo::User(user) => {
                user_id = Some(user.base.id.clone());
                let (local_agent, local_model) = local_selection(user);
                result.insert(
                    user.base.id.clone(),
                    UserSelection {
                        agent: local_agent.unwrap_or_else(|| agent.clone()),
                        model: local_model.unwrap_or_else(|| model.clone()),
                    },
                );
            }
            SessionMessageInfo::Shell(_) => {
                user_id = None;
            }
            SessionMessageInfo::Assistant(assistant) => {
                agent = assistant.agent.clone();
                model = assistant.model.clone();
                if let Some(id) = &user_id {
                    result.insert(
                        id.clone(),
                        UserSelection {
                            agent: agent.clone(),
                            model: model.clone(),
                        },
                    );
                }
            }
            _ => {}
        }
    }
    result
}

/// 为每条用户消息解析上一条用户消息所选择的代理与模型。
pub fn index_previous_selection(messages: &[SessionMessageInfo]) -> HashMap<String, UserSelection> {
    struct PreviousSelection {
        chosen_agent: Option<String>,
        chosen_model: Option<ModelRef>,
        current_agent: String,
        current_model: ModelRef,
    }
    let mut result: HashMap<String, UserSelection> = HashMap::new();
    let mut agent = String::new();
    let mut model = ModelRef {
        id: String::new(),
        provider_id: String::new(),
        variant: None,
    };
    let mut previous: Option<PreviousSelection> = None;
    for message in messages {
        match message {
            SessionMessageInfo::AgentSwitched(message) => {
                agent = message.agent.clone();
            }
            SessionMessageInfo::ModelSwitched(message) => {
                model = message.model.clone();
            }
            SessionMessageInfo::Assistant(assistant) => {
                agent = assistant.agent.clone();
                model = assistant.model.clone();
                if let Some(state) = previous.as_mut() {
                    if state.chosen_agent.is_none() {
                        state.chosen_agent = Some(assistant.agent.clone());
                    }
                    if state.chosen_model.is_none() {
                        state.chosen_model = Some(assistant.model.clone());
                    }
                }
            }
            SessionMessageInfo::User(user) => {
                if let Some(state) = &previous {
                    result.insert(
                        user.base.id.clone(),
                        UserSelection {
                            agent: state
                                .chosen_agent
                                .clone()
                                .unwrap_or_else(|| state.current_agent.clone()),
                            model: state
                                .chosen_model
                                .clone()
                                .unwrap_or_else(|| state.current_model.clone()),
                        },
                    );
                }
                let (local_agent, local_model) = local_selection(user);
                previous = Some(PreviousSelection {
                    chosen_agent: local_agent,
                    chosen_model: local_model,
                    current_agent: agent.clone(),
                    current_model: model.clone(),
                });
            }
            _ => {}
        }
    }
    result
}

/// 按所属用户消息归类助手消息。
pub fn index_assistant_messages<'a>(
    messages: &'a [SessionMessageInfo],
) -> HashMap<String, Vec<&'a AssistantMessage>> {
    let mut result: HashMap<String, Vec<&AssistantMessage>> = HashMap::new();
    let mut user_id: Option<String> = None;
    for message in messages {
        match message {
            SessionMessageInfo::User(user) => {
                user_id = (!user.base.id.is_empty()).then(|| user.base.id.clone());
            }
            SessionMessageInfo::Shell(_) => {
                user_id = None;
            }
            SessionMessageInfo::Assistant(assistant) => {
                let key = match &user_id {
                    Some(id) => id.clone(),
                    None => {
                        let id = assistant.base.id.clone();
                        user_id = Some(id.clone());
                        id
                    }
                };
                result.entry(key).or_default().push(assistant);
            }
            _ => {}
        }
    }
    result
}

struct HeadingMatch {
    index: usize,
    value: String,
}

fn last_regex_heading(markdown: &str, pattern: &Regex, strip_html: bool) -> Option<HeadingMatch> {
    let mut best: Option<HeadingMatch> = None;
    for captures in pattern.captures_iter(markdown) {
        let raw = captures
            .get(1)
            .or_else(|| captures.get(2))
            .map(|capture| capture.as_str())
            .unwrap_or("");
        let transformed: Cow<'_, str> = if strip_html {
            Cow::Owned(HTML_TAG.replace_all(raw, " ").into_owned())
        } else {
            Cow::Borrowed(raw)
        };
        let value = clean_heading(&transformed);
        if value.is_empty() {
            continue;
        }
        let index = captures.get(0).map(|capture| capture.start()).unwrap_or(0);
        best = Some(HeadingMatch { index, value });
    }
    best
}

fn last_strong_heading(markdown: &str) -> Option<HeadingMatch> {
    let mut best: Option<HeadingMatch> = None;
    let mut offset = 0usize;
    for line in markdown.split_inclusive('\n') {
        let content = line.strip_suffix('\n').unwrap_or(line);
        let trimmed = content.trim();
        let raw = trimmed
            .strip_prefix("**")
            .and_then(|rest| rest.strip_suffix("**"))
            .filter(|inner| !inner.is_empty() && !inner.contains("**"))
            .or_else(|| {
                trimmed
                    .strip_prefix("__")
                    .and_then(|rest| rest.strip_suffix("__"))
                    .filter(|inner| !inner.is_empty() && !inner.contains("__"))
            });
        if let Some(raw) = raw {
            let value = clean_heading(raw);
            if !value.is_empty() {
                best = Some(HeadingMatch {
                    index: offset,
                    value,
                });
            }
        }
        offset += line.len();
    }
    best
}

fn clean_heading(value: &str) -> String {
    let code = CLEAN_CODE.replace_all(value, "$1");
    let link = CLEAN_LINK.replace_all(&code, "$1");
    let plain = CLEAN_MARK.replace_all(&link, "");
    plain.trim().to_string()
}

/// 提取推理文本中最后出现的标题。
pub fn reasoning_heading(text: &str) -> Option<String> {
    let markdown = text.replace("\r\n", "\n").replace('\r', "\n");
    let html = last_regex_heading(&markdown, &HTML_HEADING, true);
    let atx = last_regex_heading(&markdown, &ATX_HEADING, false);
    let setext = last_regex_heading(&markdown, &SETEXT_HEADING, false);
    let strong = last_strong_heading(&markdown);
    let latest =
        [html, atx, strong]
            .into_iter()
            .fold(None::<HeadingMatch>, |best, current| {
                match (best, current) {
                    (None, None) => None,
                    (None, Some(current)) => Some(current),
                    (Some(best), None) => Some(best),
                    (Some(best), Some(current)) => {
                        if current.index >= best.index {
                            Some(current)
                        } else {
                            Some(best)
                        }
                    }
                }
            });
    latest.or(setext).map(|heading| heading.value)
}
