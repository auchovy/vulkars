// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 建议补全下拉：触发解析、过滤、高亮选择与展示模型。
//!
//! 对应 Electron `packages/app/src/composer/suggestions/machine.ts`
//! 与 `editor/interaction.ts` 里的斜杠命令、文件提及和历史搜索。

use gpui::{App, ClickEvent, Div, ScrollHandle, Stateful, Window};

use crate::composer::view::suggestions::{
    SuggestionEntry, SuggestionEntryKind, SuggestionGroup, SuggestionsView,
};
use theme::Theme;

/// 补全项的类别。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SuggestionKind {
    Command,
    File,
    Session,
    History,
}

/// 一条可选择的补全项。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Suggestion {
    pub id: String,
    pub kind: SuggestionKind,
    pub label: String,
    pub description: String,
}

impl Suggestion {
    pub fn command(label: &str, description: &str) -> Self {
        Self {
            id: format!("command:{label}"),
            kind: SuggestionKind::Command,
            label: label.to_string(),
            description: description.to_string(),
        }
    }

    pub fn file(name: &str, path: &str) -> Self {
        Self {
            id: format!("file:{path}"),
            kind: SuggestionKind::File,
            label: name.to_string(),
            description: path.to_string(),
        }
    }

    pub fn session(label: &str, description: &str) -> Self {
        Self {
            id: format!("session:{label}"),
            kind: SuggestionKind::Session,
            label: label.to_string(),
            description: description.to_string(),
        }
    }
}

/// 当前打开的补全类型。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PopoverKind {
    Command,
    Mention,
    History,
}

/// 草稿光标前文本解析出的补全触发。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Trigger {
    Command { query: String },
    Mention { query: String, start: usize },
}

/// 从光标前的文本判断是否正在输入触发符。
///
/// 顺序与 Electron 一致：先看 `@` 提及，再看行首 `/` 命令。
/// `mention_open` 为真时允许查询里带单个空格（多词会话标题）。
pub fn detect_trigger(before_cursor: &str, mention_open: bool) -> Option<Trigger> {
    if let Some(trigger) = detect_mention(before_cursor, mention_open) {
        return Some(trigger);
    }
    detect_command(before_cursor)
}

fn detect_command(before_cursor: &str) -> Option<Trigger> {
    let rest = before_cursor.strip_prefix('/')?;
    if rest.chars().any(char::is_whitespace) {
        return None;
    }
    Some(Trigger::Command {
        query: rest.to_string(),
    })
}

fn detect_mention(before_cursor: &str, open: bool) -> Option<Trigger> {
    let chars: Vec<char> = before_cursor.chars().collect();
    let at = chars.iter().rposition(|ch| *ch == '@')?;
    if at > 0 && !chars[at - 1].is_whitespace() {
        return None;
    }
    let raw: String = chars[at + 1..].iter().collect();
    if raw.contains("  ") || raw.chars().any(|ch| ch != ' ' && ch.is_whitespace()) {
        return None;
    }
    if !open && raw.chars().any(char::is_whitespace) {
        return None;
    }
    Some(Trigger::Mention {
        query: raw.trim_start().to_string(),
        start: at,
    })
}

/// 由已提交草稿生成历史补全项；索引 0 为最新一条。
pub fn history_suggestions(entries: &[String]) -> Vec<Suggestion> {
    entries
        .iter()
        .enumerate()
        .map(|(index, text)| Suggestion {
            id: format!("history:{index}"),
            kind: SuggestionKind::History,
            label: text.clone(),
            description: String::new(),
        })
        .collect()
}

/// 默认斜杠命令集合；主 agent 可替换为服务端下发的命令列表。
pub fn default_commands() -> Vec<Suggestion> {
    vec![
        Suggestion::command("/clear", "清空当前对话"),
        Suggestion::command("/compact", "压缩当前对话历史"),
        Suggestion::command("/help", "查看可用命令与快捷键"),
        Suggestion::command("/init", "为当前项目生成说明文件"),
        Suggestion::command("/model", "切换当前模型"),
        Suggestion::command("/plan", "切换到计划模式"),
        Suggestion::command("/review", "审查当前工作区改动"),
        Suggestion::command("/undo", "撤销上一步操作"),
    ]
}

/// 补全下拉的展示与高亮状态；过滤后的第一项默认高亮。
#[derive(Clone, Debug, Default)]
pub struct SuggestionList {
    kind: Option<PopoverKind>,
    query: String,
    source: Vec<Suggestion>,
    items: Vec<Suggestion>,
    active: Option<usize>,
    chosen: bool,
}

impl SuggestionList {
    pub fn is_open(&self) -> bool {
        self.kind.is_some()
    }

    pub fn kind(&self) -> Option<PopoverKind> {
        self.kind
    }

    pub fn query(&self) -> &str {
        &self.query
    }

    pub fn items(&self) -> &[Suggestion] {
        &self.items
    }

    pub fn active_index(&self) -> Option<usize> {
        self.active
    }

    pub fn active(&self) -> Option<&Suggestion> {
        self.active.and_then(|index| self.items.get(index))
    }

    pub fn open_commands(&mut self, query: &str, candidates: &[Suggestion]) {
        self.open(PopoverKind::Command, query, candidates.to_vec());
    }

    pub fn open_mentions(&mut self, query: &str, candidates: &[Suggestion]) {
        self.open(PopoverKind::Mention, query, candidates.to_vec());
    }

    /// 候选集变化时重新过滤：用户已手动选择且仍在结果中则保留高亮，否则回到第一项。
    pub fn refresh_commands(&mut self, candidates: &[Suggestion]) {
        self.refresh(PopoverKind::Command, candidates.to_vec());
    }

    pub fn refresh_mentions(&mut self, candidates: &[Suggestion]) {
        self.refresh(PopoverKind::Mention, candidates.to_vec());
    }

    fn refresh(&mut self, kind: PopoverKind, source: Vec<Suggestion>) {
        if self.kind != Some(kind) {
            return;
        }
        let previous = self
            .chosen
            .then(|| self.active().map(|item| item.id.clone()))
            .flatten();
        self.source = source;
        let Some(kind) = self.kind else {
            return;
        };
        self.items = filter(kind, &self.source, &self.query);
        let kept = previous.and_then(|id| {
            self.items
                .iter()
                .position(|item| item.id == id)
        });
        match kept {
            Some(index) => self.active = Some(index),
            None => {
                self.active = (!self.items.is_empty()).then_some(0);
                self.chosen = false;
            }
        }
    }

    pub fn open_history(&mut self, query: &str, entries: &[String]) {
        self.open(PopoverKind::History, query, history_suggestions(entries));
    }

    /// 更新查询词并重新过滤，高亮回到第一项。
    pub fn set_query(&mut self, query: &str) {
        if self.kind.is_none() {
            return;
        }
        self.query = query.to_string();
        self.refilter();
    }

    pub fn close(&mut self) {
        self.kind = None;
        self.query.clear();
        self.source.clear();
        self.items.clear();
        self.active = None;
        self.chosen = false;
    }

    /// 移动高亮项；命令与提及循环，历史在两端截停。返回高亮是否变化。
    pub fn move_active(&mut self, delta: isize) -> bool {
        if self.items.is_empty() {
            return false;
        }
        let len = self.items.len();
        let next = match self.active {
            None if delta < 0 => len - 1,
            None => 0,
            Some(index) if self.kind == Some(PopoverKind::History) => {
                (index as isize + delta).clamp(0, len as isize - 1) as usize
            }
            Some(index) => (index as isize + delta).rem_euclid(len as isize) as usize,
        };
        let changed = self.active != Some(next) || !self.chosen;
        self.active = Some(next);
        self.chosen = true;
        changed
    }

    /// 确认当前高亮项并关闭下拉。
    pub fn take_active(&mut self) -> Option<Suggestion> {
        let item = self.active().cloned()?;
        self.close();
        Some(item)
    }

    fn open(&mut self, kind: PopoverKind, query: &str, source: Vec<Suggestion>) {
        self.kind = Some(kind);
        self.query = query.to_string();
        self.source = source;
        self.refilter();
    }

    fn refilter(&mut self) {
        let Some(kind) = self.kind else {
            return;
        };
        self.items = filter(kind, &self.source, &self.query);
        self.active = (!self.items.is_empty()).then_some(0);
        self.chosen = false;
    }
}

fn filter(kind: PopoverKind, source: &[Suggestion], query: &str) -> Vec<Suggestion> {
    let needle = query.trim().to_lowercase();
    let spaced = query.chars().any(char::is_whitespace);
    match kind {
        PopoverKind::Command => source
            .iter()
            .filter(|item| item.label.to_lowercase().contains(&needle))
            .cloned()
            .collect(),
        PopoverKind::Mention => source
            .iter()
            .filter(|item| {
                // 只有会话标题含空格；查询带空格时不再回溯匹配文件。
                if spaced && item.kind != SuggestionKind::Session {
                    return false;
                }
                item.label.to_lowercase().contains(&needle)
            })
            .cloned()
            .collect(),
        PopoverKind::History => source
            .iter()
            .filter(|item| {
                item.label.to_lowercase().contains(&needle)
                    || item.description.to_lowercase().contains(&needle)
            })
            .cloned()
            .collect(),
    }
}

/// 渲染补全下拉；未打开时返回 `None`，没有匹配项时仍展示空态。
pub fn render(
    theme: &Theme,
    list: &SuggestionList,
    scroll: &ScrollHandle,
    on_pick: impl Fn(&str, &ClickEvent, &mut Window, &mut App) + Clone + 'static,
) -> Option<Stateful<Div>> {
    if !list.is_open() {
        return None;
    }
    let group = match list.kind()? {
        PopoverKind::Command => SuggestionGroup::Command,
        PopoverKind::Mention => SuggestionGroup::Mention,
        PopoverKind::History => SuggestionGroup::History,
    };
    let items = list
        .items()
        .iter()
        .map(|item| SuggestionEntry {
            id: item.id.as_str(),
            kind: match item.kind {
                SuggestionKind::Command => SuggestionEntryKind::Command,
                SuggestionKind::File => SuggestionEntryKind::File,
                SuggestionKind::Session => SuggestionEntryKind::Session,
                SuggestionKind::History => SuggestionEntryKind::History,
            },
            label: item.label.as_str(),
            description: item.description.as_str(),
        })
        .collect::<Vec<_>>();
    let view = SuggestionsView {
        group,
        active: list.active_index(),
        items: &items,
    };
    crate::composer::view::suggestions::render(theme, &view, scroll, on_pick)
}
