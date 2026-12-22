// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 回答页：把时间线快照按正文分组渲染为 GPUI 元素。
//!
//! 本模块对应 `packages/session-ui/src/answer/page.tsx` 的渲染层：入口按
//! [`AnswerAction`] 回调上抛折叠、分组、行展开与复制动作，展开状态由
//! 会话屏幕统一持有，流式重建时不会被重置。

pub mod fold;
pub mod labels;
pub mod memory;
pub mod payload;
mod scroll;
mod tree;

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use gpui::{
    AnyElement, App, ClickEvent, Div, IntoElement, Rgba, ScrollHandle, SharedString, Svg, Window,
    div, prelude::*, px,
};
use theme::Theme;
use timeline::types::{
    NodePayload, Snapshot, TimelineChild, TimelineEntry, TimelineNode, TurnStatus,
};
use ui::icons::Icon;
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

/// 回答页渲染所需的只读视图。
pub struct AnswerView<'a> {
    pub snapshot: &'a Snapshot,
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
    pub scrolls: &'a RefCell<HashMap<String, ScrollHandle>>,
}

/// 时间线条目的稳定键：节点带 `node:` 前缀，折叠块用自身键。
pub(crate) fn entry_key(entry: &TimelineEntry) -> String {
    match entry {
        TimelineEntry::Node { key } => format!("node:{key}"),
        TimelineEntry::Fold { key, .. } => key.clone(),
    }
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
pub(crate) fn flow_icon(name: &str, color: Rgba) -> AnyElement {
    div()
        .flex()
        .h(px(24.))
        .flex_shrink_0()
        .items_center()
        .child(icon_view(name, 18., color))
        .into_any_element()
}

/// 18px 的 Möbius 指示器槽位。
pub(crate) fn spinner_slot(color: Rgba, state: SpinnerState, key: &str) -> AnyElement {
    div()
        .flex()
        .size(px(18.))
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .overflow_hidden()
        .child(widgets::spinner(
            color,
            state,
            SharedString::from(format!("spinner:{key}")),
        ))
        .into_any_element()
}

/// 保留换行的等宽文本块。
pub(crate) fn pre_text(text: &str, color: Rgba) -> Div {
    let mut block = div()
        .flex()
        .flex_col()
        .min_w(px(0.))
        .text_size(px(11.))
        .line_height(px(20.))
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
    scrolls: &'a RefCell<HashMap<String, ScrollHandle>>,
    handler: Rc<dyn Fn(AnswerAction, &mut Window, &mut App)>,
    fold_keys: HashMap<usize, String>,
    closing_reply: HashMap<usize, String>,
    fold_of_child: HashMap<String, String>,
    index: HashMap<String, TimelineEntry>,
}

fn build_ctx<'b, F>(
    theme: &'b Theme,
    view: &'b AnswerView<'_>,
    selection: &'b SelectionHandle,
    handler: Rc<F>,
) -> Ctx<'b>
where
    F: Fn(AnswerAction, &mut Window, &mut App) + 'static,
{
    let mut fold_keys = HashMap::new();
    let mut fold_of_child = HashMap::new();
    let mut index = HashMap::new();
    for entry in &view.snapshot.entries {
        index.insert(entry_key(entry), entry.clone());
        if let TimelineEntry::Fold {
            turn,
            key,
            children,
            ..
        } = entry
        {
            fold_keys.insert(*turn, key.clone());
            for child in children {
                let child_key = match child {
                    TimelineChild::Node { key } => key.clone(),
                    TimelineChild::Group { key } => key.clone(),
                };
                fold_of_child.insert(child_key, key.clone());
            }
        }
    }
    let closing_reply = view
        .snapshot
        .turns
        .values()
        .filter(|turn| turn.status != TurnStatus::Open)
        .filter_map(|turn| {
            turn.answer
                .as_ref()
                .map(|answer| (turn.turn, answer.clone()))
        })
        .collect();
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
        handler,
        fold_keys,
        closing_reply,
        fold_of_child,
        index,
    }
}

impl<'a> Ctx<'a> {
    /// 折叠块是否处于折叠状态。
    pub(crate) fn is_folded(&self, key: Option<&str>) -> bool {
        let Some(key) = key else {
            return false;
        };
        let Some(TimelineEntry::Fold { turn, .. }) = self.index.get(key) else {
            return false;
        };
        let Some(value) = self.snapshot.turns.get(turn) else {
            return false;
        };
        if value.status != TurnStatus::Closed && !value.answering {
            return false;
        }
        if let Some(explicit) = self.fold_overrides.get(key) {
            return *explicit;
        }
        true
    }

    pub(crate) fn closing_reply(&self, turn: usize) -> Option<&str> {
        self.closing_reply.get(&turn).map(String::as_str)
    }

    pub(crate) fn fold_key(&self, turn: usize) -> Option<&str> {
        self.fold_keys.get(&turn).map(String::as_str)
    }

    pub(crate) fn fold_of_child(&self, key: &str) -> Option<&str> {
        self.fold_of_child.get(key).map(String::as_str)
    }

    /// 取得内部固定滚动框的持久滚动句柄。
    pub(crate) fn scroll_handle(&self, key: &str) -> ScrollHandle {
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
}

impl<'a> AnswerView<'a> {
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
        let ctx = build_ctx(theme, self, selection, Rc::new(on_action));
        for (position, entry) in self.snapshot.entries.iter().enumerate() {
            let gap =
                timeline::answer::flow_gap_px(self.snapshot, &self.snapshot.entries, position);
            let mut wrapper = div().flex().flex_col().min_w(px(0.));
            if gap > 0 {
                wrapper = wrapper.pt(px(gap as f32));
            }
            match entry {
                TimelineEntry::Node { key } => {
                    if let Some(node) = self.snapshot.nodes.get(key) {
                        if visible_node(&ctx, node) {
                            let live = self
                                .snapshot
                                .turns
                                .get(&node.turn)
                                .is_some_and(|turn| turn.status == TurnStatus::Open);
                            wrapper =
                                wrapper.child(payload::node_row(&ctx, node, live, false, false));
                        }
                    }
                }
                TimelineEntry::Fold {
                    turn,
                    key,
                    children,
                } => {
                    if let Some(turn_data) = self.snapshot.turns.get(turn) {
                        let closing = ctx.fold_key(*turn) == Some(key.as_str());
                        let open = !ctx.is_folded(Some(key.as_str()));
                        wrapper = wrapper.child(fold::render_fold(
                            &ctx, key, turn_data, children, closing, open,
                        ));
                    }
                }
            }
            inner = inner.child(wrapper);
        }
        div()
            .flex()
            .flex_col()
            .w_full()
            .min_w(px(0.))
            .overflow_hidden()
            .child(inner)
    }
}

/// 独立条目的可见性规则。
fn visible_node(ctx: &Ctx, node: &TimelineNode) -> bool {
    if !matches!(node.payload, NodePayload::Assistant { .. }) {
        return !node.is_hidden();
    }
    let owner = ctx.snapshot.turns.get(&node.turn);
    let folded = owner.is_some() && ctx.is_folded(ctx.fold_of_child(&node.key));
    if !folded || owner.is_none() {
        return false;
    }
    owner.is_some_and(|owner| owner.answer.as_deref() == Some(node.key.as_str()))
}
