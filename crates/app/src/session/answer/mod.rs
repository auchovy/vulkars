// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 回答页：把时间线快照按正文分组渲染为 GPUI 元素。
//!
//! 本模块对应 `packages/session-ui/src/answer/page.tsx` 的渲染层：入口按
//! [`AnswerAction`] 回调上抛折叠、分组、行展开与复制动作，展开状态由
//! 会话屏幕统一持有，流式重建时不会被重置。

mod edit;
pub mod fold;
pub mod labels;
pub mod memory;
pub mod payload;
mod scroll;
mod tree;

pub(crate) use scroll::ScrollState;

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::rc::Rc;

use gpui::{
    AnyElement, App, ClickEvent, Div, IntoElement, Rgba, SharedString, Svg, Window, div, prelude::*,
    px,
};
use theme::Theme;
use timeline::shared::{Shared, SharedText};
use timeline::types::{
    NodePayload, Snapshot, TimelineChild, TimelineEntry, TimelineNode, TurnStatus,
};
use ui::icons::Icon;
use ui::markdown::{self, MarkdownDocs, MarkdownKind};
use ui::widgets::{self, SelectionHandle, SpinnerState};

/// 回答页抛给会话屏幕的动作。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AnswerAction {
    /// 展开或折叠一轮的过程块。
    ToggleFold(String),
    /// 展开或折叠一个过程分组。
    ToggleGroup { key: String, open: bool },
    /// 展开或折叠一行（工具、思考、通知、重复步骤、用户长文本）。
    ToggleRow(String),
    /// 复制一段文本到剪贴板。
    Copy(String),
    /// 从此回答派生会话。
    Fork(String),
}

/// 虚拟列表中的一行；顶层 assistant 正文按 Markdown 顶层块展平。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnswerRow {
    /// 完整渲染一个顶层条目。
    Entry { position: usize },
    /// 渲染顶层 assistant 正文的第 `block` 个 Markdown 块。
    Block { entry: usize, block: usize },
}

impl AnswerRow {
    /// 本行所属的顶层条目位置。
    pub fn entry_position(self) -> usize {
        match self {
            Self::Entry { position } => position,
            Self::Block { entry, .. } => entry,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RowEntry {
    /// 非展平条目或零块的助手正文，占一行完整渲染。
    Entry,
    /// 展平的顶层助手正文，记录 Markdown 顶层块数。
    Flattened(usize),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RowIdentity {
    Entry,
    Blocks(usize),
}

impl RowEntry {
    fn rows(self) -> usize {
        match self {
            Self::Entry => 1,
            Self::Flattened(0) => 1,
            Self::Flattened(blocks) => blocks,
        }
    }

    fn identity(self) -> RowIdentity {
        match self {
            Self::Entry | Self::Flattened(0) => RowIdentity::Entry,
            Self::Flattened(blocks) => RowIdentity::Blocks(blocks),
        }
    }
}

/// 行数或条目顺序变化时通知虚拟列表的操作。
pub enum RowSplice {
    Reset(usize),
    Splice { range: Range<usize>, count: usize },
}

/// 一次行计划更新需要同步给虚拟列表的操作。
///
/// 行数变化后还需重测那些行数未变但内容高度可能变化的行，否则列表会沿用
/// 旧缓存高度，流式增长的行会被截断。
#[derive(Default)]
pub struct RowPatch {
    pub structural: Option<RowSplice>,
    pub remeasure: Option<Range<usize>>,
}

/// 虚拟列表的行计划：按条目缓存行数与前缀和，只更新发生变化的条目。
#[derive(Clone, Default)]
pub struct AnswerRows {
    entries: Vec<RowEntry>,
    /// `starts[i]` 是第 i 个条目的首行位置，末尾保存总行数。
    starts: Vec<usize>,
}

impl AnswerRows {
    pub fn clear(&mut self) {
        self.entries.clear();
        self.starts.clear();
    }

    pub fn total(&self) -> usize {
        self.starts.last().copied().unwrap_or(0)
    }

    /// 列表行位置对应的实际渲染行。
    pub fn row_at(&self, position: usize) -> Option<AnswerRow> {
        if position >= self.total() || self.entries.is_empty() {
            return None;
        }
        let index = self
            .starts
            .partition_point(|&start| start <= position)
            .checked_sub(1)?;
        let entry = *self.entries.get(index)?;
        let offset = position - self.starts[index];
        match entry {
            RowEntry::Entry | RowEntry::Flattened(0) => (offset == 0)
                .then_some(AnswerRow::Entry { position: index }),
            RowEntry::Flattened(_) => Some(AnswerRow::Block {
                entry: index,
                block: offset,
            }),
        }
    }

    /// 顶层条目占据的虚拟列表行区间。
    pub fn entry_range(&self, position: usize) -> Option<Range<usize>> {
        if position >= self.entries.len() {
            return None;
        }
        let start = self.starts[position];
        let end = self.starts[position + 1];
        (end > start).then_some(start..end)
    }

    /// 按新视图刷新行计划；未变化节点的块数直接复用，不重复同步文档。
    ///
    /// `refresh_visibility` 表示折叠/展开状态发生变化，需要重新判断条目
    /// 是否展平；普通流式更新可以按位置复用未变化条目的行数。
    pub fn update(
        &mut self,
        view: &AnswerView<'_>,
        previous: Option<&Snapshot>,
        refresh_visibility: bool,
    ) -> RowPatch {
        if let Some(old_snapshot) = previous
            && old_snapshot.entries.len() == self.entries.len()
            && (old_snapshot.entries.ptr_eq(&view.snapshot.entries)
                || old_snapshot.entries == view.snapshot.entries)
        {
            return self.update_aligned(view, old_snapshot, refresh_visibility);
        }
        self.update_full(view, previous)
    }

    fn update_aligned(
        &mut self,
        view: &AnswerView<'_>,
        old_snapshot: &Snapshot,
        refresh_visibility: bool,
    ) -> RowPatch {
        let snapshot = view.snapshot;
        let len = self.entries.len();
        let mut first = None;
        let mut last = 0;
        let mut content: Option<(usize, usize)> = None;
        for position in 0..len {
            let old_row = self.entries[position];
            let new_row = aligned_row(view, old_snapshot, position, old_row, refresh_visibility);
            if new_row != old_row {
                self.entries[position] = new_row;
            }
            if old_row.identity() != new_row.identity() {
                first.get_or_insert(position);
                last = position;
                continue;
            }
            if entry_content_changed(
                view,
                old_snapshot,
                &old_snapshot.entries[position],
                &snapshot.entries[position],
            ) {
                content = Some(match content {
                    Some((start, _)) => (start, position),
                    None => (position, position),
                });
            }
        }
        if self.starts.len() != len + 1 {
            self.rebuild_starts();
            return RowPatch {
                structural: Some(RowSplice::Reset(self.total())),
                remeasure: None,
            };
        }
        let Some(first) = first else {
            return RowPatch {
                structural: None,
                remeasure: self.remeasure_range(content),
            };
        };
        let old_start = self.starts[first];
        let old_end = self.starts[last + 1];
        let mut total = old_start;
        for index in first..len {
            self.starts[index] = total;
            total += self.entries[index].rows();
        }
        self.starts[len] = total;
        let count = self.starts[last + 1] - old_start;
        let range = old_start..old_end;
        let structural = if range.is_empty() && count == 0 {
            None
        } else {
            Some(RowSplice::Splice { range, count })
        };
        RowPatch {
            structural,
            remeasure: self.remeasure_range(content),
        }
    }

    fn remeasure_range(&self, content: Option<(usize, usize)>) -> Option<Range<usize>> {
        content.map(|(start, end)| self.starts[start]..self.starts[end + 1])
    }

    fn update_full(&mut self, view: &AnswerView<'_>, previous: Option<&Snapshot>) -> RowPatch {
        let snapshot = view.snapshot;
        let old_len = self.entries.len();
        let old_entries = &self.entries;
        let old_starts = &self.starts;
        let old_snapshot = previous.filter(|old| old.entries.len() == old_len);
        let mut old_indices: HashMap<&str, usize> = HashMap::with_capacity(old_len);
        if let Some(old_snapshot) = old_snapshot {
            for (index, entry) in old_snapshot.entries.iter().enumerate() {
                old_indices.insert(answer_entry_key(entry), index);
            }
        }

        let mut entries = Vec::with_capacity(snapshot.entries.len());
        for position in 0..snapshot.entries.len() {
            let entry = if let Some((node, text, streaming)) = view.flattened_assistant(position)
            {
                let reused = old_snapshot.and_then(|old_snapshot| {
                    let old_index =
                        *old_indices.get(answer_entry_key(&snapshot.entries[position]))?;
                    let old_node = old_snapshot.nodes.get(&node.key)?;
                    let RowEntry::Flattened(blocks) = *old_entries.get(old_index)? else {
                        return None;
                    };
                    old_node.ptr_eq(node).then_some(blocks)
                });
                let blocks = reused.unwrap_or_else(|| {
                    view.docs
                        .doc(&node.key, text, Some(text.origin()), streaming)
                        .block_count()
                });
                RowEntry::Flattened(blocks)
            } else {
                RowEntry::Entry
            };
            entries.push(entry);
        }
        let mut starts = Vec::with_capacity(entries.len() + 1);
        let mut total = 0;
        for entry in &entries {
            starts.push(total);
            total += entry.rows();
        }
        starts.push(total);

        let sync = sync_patch(
            old_snapshot,
            old_entries,
            old_starts,
            old_len,
            snapshot,
            &entries,
            &starts,
        );
        let mut patch = RowPatch {
            structural: sync.structural,
            remeasure: None,
        };
        if let Some(old_snapshot) = old_snapshot
            && !matches!(patch.structural, Some(RowSplice::Reset(_)))
        {
            let new_len = entries.len();
            let pairs = (0..sync.prefix).map(|position| (position, position)).chain(
                (0..sync.suffix).map(|offset| {
                    (
                        old_len - sync.suffix + offset,
                        new_len - sync.suffix + offset,
                    )
                }),
            );
            let mut content: Option<(usize, usize)> = None;
            for (old_pos, new_pos) in pairs {
                if entry_content_changed(
                    view,
                    old_snapshot,
                    &old_snapshot.entries[old_pos],
                    &snapshot.entries[new_pos],
                ) {
                    content = Some(match content {
                        Some((start, _)) => (start, new_pos),
                        None => (new_pos, new_pos),
                    });
                }
            }
            patch.remeasure = content.map(|(start, end)| starts[start]..starts[end + 1]);
        }
        self.entries = entries;
        self.starts = starts;
        patch
    }

    fn rebuild_starts(&mut self) {
        self.starts.clear();
        self.starts.reserve(self.entries.len() + 1);
        let mut total = 0;
        for entry in &self.entries {
            self.starts.push(total);
            total += entry.rows();
        }
        self.starts.push(total);
    }
}

/// 位置对齐时计算单个条目的行计划；节点与轮次未变时直接复用旧行。
fn aligned_row(
    view: &AnswerView<'_>,
    old_snapshot: &Snapshot,
    position: usize,
    old_row: RowEntry,
    refresh_visibility: bool,
) -> RowEntry {
    let snapshot = view.snapshot;
    let TimelineEntry::Node { key } = &snapshot.entries[position] else {
        return RowEntry::Entry;
    };
    let Some(node) = snapshot.nodes.get(key) else {
        return RowEntry::Entry;
    };
    if !matches!(node.payload, NodePayload::Assistant { .. }) {
        return RowEntry::Entry;
    }
    let old_node = old_snapshot.nodes.get(key);
    let unchanged = old_node.is_some_and(|old| old.ptr_eq(node));
    if !refresh_visibility
        && unchanged
        && old_snapshot.turns.get(&node.turn) == snapshot.turns.get(&node.turn)
    {
        return old_row;
    }
    let Some((node, text, streaming)) = view.flattened_assistant(position) else {
        return RowEntry::Entry;
    };
    let reused = old_node.and_then(|old| {
        old.ptr_eq(node)
            .then_some(old_row)
            .and_then(|row| match row {
                RowEntry::Flattened(blocks) => Some(blocks),
                RowEntry::Entry => None,
            })
    });
    let blocks = reused.unwrap_or_else(|| {
        view.docs
            .doc(&node.key, text, Some(text.origin()), streaming)
            .block_count()
    });
    RowEntry::Flattened(blocks)
}

fn answer_entry_key(entry: &TimelineEntry) -> &str {
    match entry {
        TimelineEntry::Node { key } | TimelineEntry::Fold { key, .. } => key,
    }
}

fn same_row_segment(
    old_entry: &TimelineEntry,
    old_row: RowEntry,
    new_entry: &TimelineEntry,
    new_row: RowEntry,
) -> bool {
    answer_entry_key(old_entry) == answer_entry_key(new_entry)
        && old_row.identity() == new_row.identity()
}

/// 条目结构同步结果；`prefix` 与 `suffix` 是按位置对齐、无需增删行的段。
struct RowSync {
    structural: Option<RowSplice>,
    prefix: usize,
    suffix: usize,
}

fn sync_patch(
    old_snapshot: Option<&Snapshot>,
    old_entries: &[RowEntry],
    old_starts: &[usize],
    old_len: usize,
    new_snapshot: &Snapshot,
    new_entries: &[RowEntry],
    new_starts: &[usize],
) -> RowSync {
    let new_len = new_entries.len();
    let new_total = new_starts.last().copied().unwrap_or(0);
    let clear = || RowSync {
        structural: None,
        prefix: 0,
        suffix: 0,
    };
    let reset = |count: usize| RowSync {
        structural: Some(RowSplice::Reset(count)),
        prefix: 0,
        suffix: 0,
    };
    let Some(old_snapshot) = old_snapshot else {
        if old_len == 0 && new_len == 0 {
            return clear();
        }
        return reset(if new_len == 0 { 0 } else { new_total });
    };
    if old_len == 0 && new_len == 0 {
        return clear();
    }
    if old_len == 0 {
        return reset(new_total);
    }
    if new_len == 0 {
        return reset(0);
    }
    let mut prefix = 0;
    while prefix < old_len
        && prefix < new_len
        && same_row_segment(
            &old_snapshot.entries[prefix],
            old_entries[prefix],
            &new_snapshot.entries[prefix],
            new_entries[prefix],
        )
    {
        prefix += 1;
    }
    let mut suffix = 0;
    while suffix < old_len - prefix
        && suffix < new_len - prefix
        && same_row_segment(
            &old_snapshot.entries[old_len - 1 - suffix],
            old_entries[old_len - 1 - suffix],
            &new_snapshot.entries[new_len - 1 - suffix],
            new_entries[new_len - 1 - suffix],
        )
    {
        suffix += 1;
    }
    if prefix == old_len && prefix == new_len {
        return RowSync {
            structural: None,
            prefix,
            suffix,
        };
    }
    let range = old_starts[prefix]..old_starts[old_len - suffix];
    let count = new_starts[new_len - suffix] - new_starts[prefix];
    let structural = if range.is_empty() && count == 0 {
        None
    } else {
        Some(RowSplice::Splice { range, count })
    };
    RowSync {
        structural,
        prefix,
        suffix,
    }
}

/// 同一位置条目的内容是否可能改变渲染高度；仅结构变化由行数同步处理。
fn entry_content_changed(
    view: &AnswerView<'_>,
    old_snapshot: &Snapshot,
    old_entry: &TimelineEntry,
    new_entry: &TimelineEntry,
) -> bool {
    let snapshot = view.snapshot;
    match (old_entry, new_entry) {
        (TimelineEntry::Node { key: old_key }, TimelineEntry::Node { key })
            if old_key == key =>
        {
            node_or_turn_changed(old_snapshot, snapshot, key)
        }
        (
            TimelineEntry::Fold {
                turn: old_turn,
                key: old_key,
                ..
            },
            TimelineEntry::Fold {
                turn,
                key,
                children,
            },
        ) if old_key == key && old_turn == turn => {
            if old_entry != new_entry
                || old_snapshot.turns.get(turn) != snapshot.turns.get(turn)
            {
                return true;
            }
            let Some(turn_data) = snapshot.turns.get(turn) else {
                return true;
            };
            let expandable = turn_data.status == TurnStatus::Closed || turn_data.answering;
            let open = !expandable
                || !view
                    .index
                    .is_folded(snapshot, view.fold_overrides, Some(key.as_str()));
            open && children
                .iter()
                .any(|child| child_changed(old_snapshot, snapshot, child))
        }
        _ => false,
    }
}

fn node_or_turn_changed(old_snapshot: &Snapshot, snapshot: &Snapshot, key: &str) -> bool {
    let Some(node) = snapshot.nodes.get(key) else {
        return true;
    };
    let unchanged = old_snapshot
        .nodes
        .get(key)
        .is_some_and(|old_node| old_node.ptr_eq(node));
    !unchanged || old_snapshot.turns.get(&node.turn) != snapshot.turns.get(&node.turn)
}

fn child_changed(old_snapshot: &Snapshot, snapshot: &Snapshot, child: &TimelineChild) -> bool {
    match child {
        TimelineChild::Node { key } => node_ptr_changed(old_snapshot, snapshot, key),
        TimelineChild::Group { key } => group_changed(old_snapshot, snapshot, key),
    }
}

fn node_ptr_changed(old_snapshot: &Snapshot, snapshot: &Snapshot, key: &str) -> bool {
    match (old_snapshot.nodes.get(key), snapshot.nodes.get(key)) {
        (Some(old_node), Some(node)) => !old_node.ptr_eq(node),
        _ => true,
    }
}

fn group_changed(old_snapshot: &Snapshot, snapshot: &Snapshot, key: &str) -> bool {
    let (Some(old_group), Some(group)) =
        (old_snapshot.groups.get(key), snapshot.groups.get(key))
    else {
        return true;
    };
    !old_group.ptr_eq(group)
        || group
            .members
            .iter()
            .any(|member| node_ptr_changed(old_snapshot, snapshot, member))
}

/// 由快照派生的稳定索引；投影更新时重建一次，渲染任意条目都直接复用。
#[derive(Default)]
pub struct AnswerIndex {
    fold_keys: HashMap<usize, String>,
    closing_reply: HashMap<usize, String>,
    fold_of_child: HashMap<String, String>,
    entry_indices: HashMap<String, usize>,
}

impl AnswerIndex {
    pub fn new(snapshot: &Snapshot) -> Self {
        let mut index = Self::default();
        for (position, entry) in snapshot.entries.iter().enumerate() {
            match entry {
                TimelineEntry::Node { key } => {
                    index.entry_indices.insert(key.clone(), position);
                }
                TimelineEntry::Fold {
                    turn,
                    key,
                    children,
                } => {
                    index.entry_indices.insert(key.clone(), position);
                    index.fold_keys.insert(*turn, key.clone());
                    for child in children {
                        let child_key = match child {
                            TimelineChild::Node { key } => key,
                            TimelineChild::Group { key } => key,
                        };
                        index
                            .fold_of_child
                            .insert(child_key.clone(), key.clone());
                        index.entry_indices.insert(child_key.clone(), position);
                        if let TimelineChild::Group { key: group_key } = child {
                            index.index_group_members(snapshot, group_key, position);
                        }
                    }
                }
            }
        }
        for turn in snapshot.turns.values() {
            if turn.status == TurnStatus::Open {
                continue;
            }
            if let Some(answer) = &turn.answer {
                index.closing_reply.insert(turn.turn, answer.clone());
            }
        }
        index
    }

    /// 把折叠过程组内的行键也归属到该折叠条目，展开/收起时能精确重测这一项。
    fn index_group_members(&mut self, snapshot: &Snapshot, key: &str, position: usize) {
        let Some(group) = snapshot.groups.get(key) else {
            return;
        };
        for member in &group.members {
            self.entry_indices.entry(member.clone()).or_insert(position);
        }
        for item in &group.items {
            match item {
                timeline::types::GroupItem::Row { key } => {
                    self.entry_indices.entry(key.clone()).or_insert(position);
                }
                timeline::types::GroupItem::Repeat { key, members, .. } => {
                    self.entry_indices.entry(key.clone()).or_insert(position);
                    for member in members {
                        self.entry_indices.entry(member.clone()).or_insert(position);
                    }
                }
            }
        }
        for key in &group.uncategorized {
            self.entry_indices.entry(key.clone()).or_insert(position);
        }
    }

    /// 顶层条目在快照中的位置；节点与分组键会解析到其所属的顶层条目。
    pub fn entry_index(&self, key: &str) -> Option<usize> {
        self.entry_indices.get(key).copied()
    }

    /// 折叠块是否处于折叠状态。
    pub fn is_folded(
        &self,
        snapshot: &Snapshot,
        fold_overrides: &HashMap<String, bool>,
        key: Option<&str>,
    ) -> bool {
        let Some(key) = key else {
            return false;
        };
        let Some(position) = self.entry_index(key) else {
            return false;
        };
        let Some(TimelineEntry::Fold { turn, .. }) = snapshot.entries.get(position) else {
            return false;
        };
        let Some(value) = snapshot.turns.get(turn) else {
            return false;
        };
        if value.status != TurnStatus::Closed && !value.answering {
            return false;
        }
        if let Some(explicit) = fold_overrides.get(key) {
            return *explicit;
        }
        true
    }
}

/// 回答页渲染所需的只读视图。
pub struct AnswerView<'a> {
    pub snapshot: &'a Snapshot,
    /// 投影期一次构建的折叠与条目索引。
    pub index: &'a AnswerIndex,
    /// 折叠块的显式开关覆盖；缺省按轮次状态默认折叠。
    pub fold_overrides: &'a HashMap<String, bool>,
    /// 分组的显式展开状态；缺省时按分组内是否有展开行决定。
    pub open_groups: &'a HashMap<String, bool>,
    /// 显式展开的行键（工具、思考、通知、重复步骤、长输入）。
    pub open_rows: &'a HashSet<String>,
    /// 当前时间（Unix 毫秒），用于计算运行中轮次的耗时。
    pub now_ms: i64,
    /// 窗口视口高度（逻辑像素），用于限制展开分组的最大高度。
    pub viewport_height: f32,
    /// 内部固定滚动框的滚动状态，按稳定键跨帧复用。
    pub scrolls: &'a RefCell<HashMap<String, Rc<ScrollState>>>,
    /// 按稳定键跨帧复用的 Markdown 文档状态。
    pub docs: &'a MarkdownDocs,
}

/// 按线上图标名解析内嵌图标，未知名称回退到通用工具图标。
pub(crate) fn icon_from_name(name: &str) -> Icon {
    Icon::from_name(name).unwrap_or(match name {
        "file-document" => Icon::FileDocument,
        _ => Icon::AnswerTool,
    })
}

pub(crate) fn icon_view(name: &str, size: f32, color: Rgba) -> Svg {
    icon_from_name(name).view(size, color)
}

/// 渲染工具/步骤前面的图标槽。
pub(crate) fn flow_icon(theme: &Theme, name: &str, color: Rgba) -> AnyElement {
    let scale = theme.typography.body_scale();
    div()
        .flex()
        .h(px(24. * scale))
        .flex_shrink_0()
        .items_center()
        .child(icon_view(name, 18. * scale, color))
        .into_any_element()
}

/// 随正文字号缩放的 Orbital Capture 指示器槽位。
pub(crate) fn spinner_slot(
    theme: &Theme,
    color: Rgba,
    state: SpinnerState,
    key: &str,
) -> AnyElement {
    let size = theme.typography.body_size(18.);
    div()
        .flex()
        .size(px(size))
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .overflow_hidden()
        .child(
            widgets::spinner(color, state, SharedString::from(format!("spinner:{key}")))
                .with_size(px(size)),
        )
        .into_any_element()
}

/// 保留换行的等宽文本块。
pub(crate) fn pre_text(theme: &Theme, text: &str, color: Rgba) -> Div {
    let mut block = div()
        .flex()
        .flex_col()
        .min_w(px(0.))
        .text_size(px(theme.typography.body_size(11.)))
        .line_height(px(theme.typography.body_size(20.)))
        .text_color(color);
    for line in text.split('\n') {
        let content = if line.is_empty() {
            SharedString::from(" ")
        } else {
            SharedString::from(line.to_string())
        };
        block = block.child(div().min_w(px(0.)).child(content));
    }
    block
}

/// 渲染上下文，持有快照索引与动作回调。
pub(crate) struct Ctx<'a> {
    pub theme: &'a Theme,
    pub snapshot: &'a Snapshot,
    pub selection: &'a SelectionHandle,
    pub fold_overrides: &'a HashMap<String, bool>,
    pub open_groups: &'a HashMap<String, bool>,
    pub open_rows: &'a HashSet<String>,
    pub now_ms: i64,
    pub viewport_height: f32,
    scrolls: &'a RefCell<HashMap<String, Rc<ScrollState>>>,
    docs: &'a MarkdownDocs,
    handler: Rc<dyn Fn(AnswerAction, &mut Window, &mut App)>,
    index: &'a AnswerIndex,
}

fn build_ctx<'b>(
    theme: &'b Theme,
    view: &'b AnswerView<'_>,
    selection: &'b SelectionHandle,
    handler: Rc<dyn Fn(AnswerAction, &mut Window, &mut App)>,
) -> Ctx<'b> {
    Ctx {
        theme,
        snapshot: view.snapshot,
        selection,
        fold_overrides: view.fold_overrides,
        open_groups: view.open_groups,
        open_rows: view.open_rows,
        now_ms: view.now_ms,
        viewport_height: view.viewport_height,
        scrolls: view.scrolls,
        docs: view.docs,
        handler,
        index: view.index,
    }
}

impl<'a> Ctx<'a> {
    /// 折叠块是否处于折叠状态。
    pub(crate) fn is_folded(&self, key: Option<&str>) -> bool {
        self.index
            .is_folded(self.snapshot, self.fold_overrides, key)
    }

    /// 用跨帧文档状态渲染可选择的 Markdown，未变化时只做常数级同步。
    pub(crate) fn markdown_selectable(
        &self,
        key: &str,
        text: &str,
        revision: Option<u64>,
        kind: MarkdownKind,
        streaming: bool,
        block_prefix: impl Into<SharedString>,
    ) -> AnyElement {
        let doc = self.docs.doc(key, text, revision, streaming);
        markdown::render_doc_selectable(
            self.theme,
            &doc,
            text,
            kind,
            self.selection,
            block_prefix,
        )
    }

    /// 用跨帧文档状态渲染整段 Markdown。
    pub(crate) fn markdown(
        &self,
        key: &str,
        text: &str,
        revision: Option<u64>,
        kind: MarkdownKind,
        streaming: bool,
    ) -> AnyElement {
        let doc = self.docs.doc(key, text, revision, streaming);
        markdown::render_doc(self.theme, &doc, text, kind)
    }

    pub(crate) fn closing_reply(&self, turn: usize) -> Option<&str> {
        self.index
            .closing_reply
            .get(&turn)
            .map(String::as_str)
    }

    pub(crate) fn fold_key(&self, turn: usize) -> Option<&str> {
        self.index.fold_keys.get(&turn).map(String::as_str)
    }

    /// 取得内部固定滚动框的持久状态。
    pub(crate) fn scroll_state(&self, key: &str) -> Rc<ScrollState> {
        self.scrolls
            .borrow_mut()
            .entry(key.to_string())
            .or_default()
            .clone()
    }

    pub(crate) fn click(
        &self,
        action: AnswerAction,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        let handler = self.handler.clone();
        move |_, window, cx| {
            cx.stop_propagation();
            handler(action.clone(), window, cx);
        }
    }

    pub(crate) fn toggle_fold(&self, key: &str) -> Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)> {
        Rc::new(self.click(AnswerAction::ToggleFold(key.to_string())))
    }

    pub(crate) fn toggle_group(
        &self,
        key: &str,
        open: bool,
    ) -> Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)> {
        Rc::new(self.click(AnswerAction::ToggleGroup {
            key: key.to_string(),
            open,
        }))
    }

    pub(crate) fn toggle_row(&self, key: &str) -> Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)> {
        Rc::new(self.click(AnswerAction::ToggleRow(key.to_string())))
    }

    pub(crate) fn copy(&self, text: &str) -> Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)> {
        Rc::new(self.click(AnswerAction::Copy(text.to_string())))
    }

    /// 共享文本的复制动作：只在点击时展开文本，不在每帧渲染时复制。
    pub(crate) fn copy_shared(
        &self,
        text: SharedText,
    ) -> Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)> {
        let handler = self.handler.clone();
        Rc::new(move |_, window, cx| {
            cx.stop_propagation();
            handler(AnswerAction::Copy(text.to_string()), window, cx);
        })
    }
}

impl<'a> AnswerView<'a> {
    /// 生成虚拟列表行计划；顶层 assistant 正文按 Markdown 顶层块展平。
    pub fn list_rows(&self) -> Vec<AnswerRow> {
        let mut rows = AnswerRows::default();
        rows.update(self, None, false);
        (0..rows.total())
            .filter_map(|position| rows.row_at(position))
            .collect()
    }

    /// 顶层可见的 assistant 正文节点；其余条目保持整行渲染。
    fn flattened_assistant(
        &self,
        position: usize,
    ) -> Option<(&'a Shared<TimelineNode>, &'a SharedText, bool)> {
        let TimelineEntry::Node { key } = self.snapshot.entries.get(position)? else {
            return None;
        };
        let node = self.snapshot.nodes.get(key)?;
        if !visible_node(self.snapshot, self.index, self.fold_overrides, node) {
            return None;
        }
        match &node.payload {
            NodePayload::Assistant { text, streaming } => Some((node, text, *streaming)),
            _ => None,
        }
    }

    /// 渲染整页回答时间线。
    pub fn render<'b, F>(
        &'b self,
        theme: &'b Theme,
        selection: &'b SelectionHandle,
        on_action: F,
    ) -> Div
    where
        F: Fn(AnswerAction, &mut Window, &mut App) + 'static,
    {
        let mut inner = div().flex().flex_col().w_full().min_w(px(0.)).pb(px(40.));
        let handler: Rc<dyn Fn(AnswerAction, &mut Window, &mut App)> = Rc::new(on_action);
        let ctx = build_ctx(theme, self, selection, handler);
        for row in self.list_rows() {
            inner = inner.child(render_row_in(&ctx, row));
        }
        div()
            .flex()
            .flex_col()
            .w_full()
            .min_w(px(0.))
            .overflow_hidden()
            .child(inner)
    }

    /// 只渲染虚拟列表中的单行；视口外的块不会被构建。
    pub fn render_row(
        &self,
        theme: &Theme,
        selection: &SelectionHandle,
        row: AnswerRow,
        handler: Rc<dyn Fn(AnswerAction, &mut Window, &mut App)>,
    ) -> AnyElement {
        let ctx = build_ctx(theme, self, selection, handler);
        render_row_in(&ctx, row)
    }
}

fn render_row_in(ctx: &Ctx<'_>, row: AnswerRow) -> AnyElement {
    match row {
        AnswerRow::Entry { position } => {
            if position >= ctx.snapshot.entries.len() {
                return div().into_any_element();
            }
            render_entry_position(ctx, position)
        }
        AnswerRow::Block { entry, block } => render_assistant_block(ctx, entry, block),
    }
}

/// 渲染顶层 assistant 正文的一个 Markdown 块；首块承担条目间距，末块承担回复操作区。
fn render_assistant_block(ctx: &Ctx<'_>, entry: usize, block: usize) -> AnyElement {
    let Some(TimelineEntry::Node { key }) = ctx.snapshot.entries.get(entry) else {
        return div().into_any_element();
    };
    let Some(node) = ctx.snapshot.nodes.get(key) else {
        return div().into_any_element();
    };
    let NodePayload::Assistant { text, streaming } = &node.payload else {
        return div().into_any_element();
    };
    let mut wrapper = div().flex().flex_col().min_w(px(0.));
    if block == 0 {
        let gap = timeline::answer::flow_gap_px(ctx.snapshot, ctx.snapshot.entries.as_slice(), entry);
        if gap > 0 {
            wrapper = wrapper.pt(px(gap as f32));
        }
    }
    wrapper
        .child(payload::assistant_block(ctx, node, text, *streaming, block))
        .into_any_element()
}

/// 渲染单个顶层条目及其与上一条之间的间距。
fn render_entry_position(ctx: &Ctx<'_>, position: usize) -> AnyElement {
    let entry = &ctx.snapshot.entries[position];
    let gap = timeline::answer::flow_gap_px(ctx.snapshot, ctx.snapshot.entries.as_slice(), position);
    let mut wrapper = div().flex().flex_col().min_w(px(0.));
    if gap > 0 {
        wrapper = wrapper.pt(px(gap as f32));
    }
    match entry {
        TimelineEntry::Node { key } => {
            if let Some(node) = ctx.snapshot.nodes.get(key) {
                if visible_node(ctx.snapshot, ctx.index, ctx.fold_overrides, node) {
                    let live = ctx
                        .snapshot
                        .turns
                        .get(&node.turn)
                        .is_some_and(|turn| turn.status == TurnStatus::Open);
                    wrapper = wrapper.child(payload::node_row(ctx, node, live, false, false));
                }
            }
        }
        TimelineEntry::Fold {
            turn,
            key,
            children,
        } => {
            if let Some(turn_data) = ctx.snapshot.turns.get(turn) {
                let closing = ctx.fold_key(*turn) == Some(key.as_str());
                let open = !ctx.is_folded(Some(key.as_str()));
                wrapper = wrapper.child(fold::render_fold(
                    ctx, key, turn_data, children, closing, open,
                ));
            }
        }
    }
    wrapper.into_any_element()
}

/// 独立条目的可见性规则。
fn visible_node(
    snapshot: &Snapshot,
    index: &AnswerIndex,
    fold_overrides: &HashMap<String, bool>,
    node: &TimelineNode,
) -> bool {
    if !matches!(node.payload, NodePayload::Assistant { .. }) {
        return !node.is_hidden();
    }
    let owner = snapshot.turns.get(&node.turn);
    let fold_key = index.fold_of_child.get(&node.key).map(String::as_str);
    let folded = owner.is_some() && index.is_folded(snapshot, fold_overrides, fold_key);
    if !folded || owner.is_none() {
        return false;
    }
    owner.is_some_and(|owner| owner.answer.as_deref() == Some(node.key.as_str()))
}

/// 全选复制：按快照顺序汇总整页文本，补充虚拟列表离屏部分。
pub fn collect_all_text(snapshot: &Snapshot) -> Option<String> {
    let mut output = String::new();
    let mut seen = HashSet::new();
    for entry in snapshot.entries.iter() {
        match entry {
            TimelineEntry::Node { key } => push_node_text(snapshot, key, &mut seen, &mut output),
            TimelineEntry::Fold { children, .. } => {
                for child in children {
                    match child {
                        TimelineChild::Node { key } => {
                            push_node_text(snapshot, key, &mut seen, &mut output);
                        }
                        TimelineChild::Group { key } => {
                            push_group_text(snapshot, key, &mut seen, &mut output);
                        }
                    }
                }
            }
        }
    }
    let trimmed = output.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

fn push_group_text<'a>(
    snapshot: &'a Snapshot,
    key: &'a str,
    seen: &mut HashSet<&'a str>,
    output: &mut String,
) {
    let Some(group) = snapshot.groups.get(key) else {
        return;
    };
    for item in &group.items {
        match item {
            timeline::types::GroupItem::Row { key } => {
                push_node_text(snapshot, key, seen, output);
            }
            timeline::types::GroupItem::Repeat { members, .. } => {
                for member in members {
                    push_node_text(snapshot, member, seen, output);
                }
            }
        }
    }
    for key in &group.uncategorized {
        push_node_text(snapshot, key, seen, output);
    }
    for key in &group.members {
        push_node_text(snapshot, key, seen, output);
    }
}

fn push_node_text<'a>(
    snapshot: &'a Snapshot,
    key: &'a str,
    seen: &mut HashSet<&'a str>,
    output: &mut String,
) {
    if !seen.insert(key) {
        return;
    }
    let Some(node) = snapshot.nodes.get(key) else {
        return;
    };
    if node.is_hidden() {
        return;
    }
    let Some(text) = node_text(&node.payload) else {
        return;
    };
    let text = text.trim_end();
    if text.is_empty() {
        return;
    }
    if !output.is_empty() {
        output.push_str("\n\n");
    }
    output.push_str(text);
}

fn node_text(payload: &NodePayload) -> Option<&str> {
    match payload {
        NodePayload::Input { text, .. }
        | NodePayload::Assistant { text, .. }
        | NodePayload::Reasoning { text, .. }
        | NodePayload::Error { text }
        | NodePayload::Retry { text, .. } => Some(text.as_str()),
        NodePayload::Notice {
            text,
            detail,
            notice,
            ..
        } => match detail {
            Some(detail) => Some(detail.as_str()),
            None if notice.is_none() => Some(text.as_str()),
            None => None,
        },
        NodePayload::Tool { .. } | NodePayload::Context { .. } => None,
    }
}
