// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 收件箱屏幕：单栏融合页，按待处理/已完成分组展示事项卡片，选中卡片内联展开详情。
//! 对应 Electron `packages/app/src/inbox/{route,detail}.tsx`。
//!
//! 视觉组件位于 [`ui::inbox`]，这里保留实体状态、数据投影与动作接线。

use gpui::{
    ClickEvent, Context, Entity, FocusHandle, KeyDownEvent, Render, Subscription, Window,
    prelude::*,
};

use ui::theme::Theme;

use crate::navigation::{Navigation, Route};

use super::model::{
    InboxAction as InboxModelAction, InboxDecision, InboxFilter, InboxItem, InboxKind, InboxState,
    InboxStatus, SourceKind, filter_items,
};
use super::view::{
    InboxAction, InboxDecisionKind, InboxDetailItemView, InboxEmptyView, InboxFactView,
    InboxGroupHeaderView, InboxGroupView, InboxItemKind, InboxItemStatus, InboxItemView,
    InboxResolutionView, InboxView,
};

/// 收件箱屏幕需要驱动层处理的效果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InboxEffect {
    Resolve {
        item: InboxItem,
        decision: InboxDecision,
    },
    Delete {
        item: InboxItem,
    },
}

/// 收件箱屏幕实体。主 agent 在路由分发处用 [`Screen::new`] 创建并按需渲染。
pub struct Screen {
    navigation: Entity<Navigation>,
    _navigation_sub: Subscription,
    pub state: InboxState,
    /// 当前展开的事项键。
    pub selected: Option<String>,
    pub query: String,
    pub filter: InboxFilter,
    pub done_collapsed: bool,
    pub loading: bool,
    pub search_open: bool,
    pub search_focus: FocusHandle,
    effects: Vec<InboxEffect>,
}

impl Screen {
    pub fn new(cx: &mut Context<Self>, navigation: Entity<Navigation>) -> Self {
        let subscription = cx.observe(&navigation, |_, _, cx| cx.notify());
        Self {
            navigation,
            _navigation_sub: subscription,
            state: InboxState::new(),
            selected: None,
            query: String::new(),
            filter: InboxFilter::All,
            done_collapsed: false,
            loading: false,
            search_open: false,
            search_focus: cx.focus_handle(),
            effects: Vec::new(),
        }
    }

    /// 取走待外部处理的效果。
    pub fn take_effects(&mut self) -> Vec<InboxEffect> {
        std::mem::take(&mut self.effects)
    }

    /// 服务端轮询结果到达后替换实时条目。
    pub fn set_items(&mut self, items: Vec<InboxItem>, cx: &mut Context<Self>) {
        self.state.set_live(items);
        cx.notify();
    }

    pub fn set_loading(&mut self, loading: bool, cx: &mut Context<Self>) {
        self.loading = loading;
        cx.notify();
    }

    /// 展开或折叠一项并标记已读。
    fn toggle(&mut self, item: &InboxItem) {
        if self.selected.as_deref() == Some(item.key.as_str()) {
            self.selected = None;
            return;
        }
        self.selected = Some(item.key.clone());
        self.state.mark_seen(item);
    }

    fn resolve(&mut self, item: &InboxItem, decision: InboxDecision) {
        self.effects.push(InboxEffect::Resolve {
            item: item.clone(),
            decision,
        });
        self.state.resolve(item, decision, vec![], now_millis());
    }

    /// 跟随来源打开对应页面；插件消息由插件自己的内容页处理。
    fn follow(&mut self, item: &InboxItem, cx: &mut Context<Self>) {
        let route = match &item.source.kind {
            SourceKind::Session => match &item.action {
                InboxModelAction::Permission { session_id, .. }
                | InboxModelAction::Form { session_id, .. }
                | InboxModelAction::OpenSession { session_id } => {
                    let server = item.key.split('\0').next().unwrap_or_default().to_string();
                    Some(Route::Session {
                        server,
                        session_id: session_id.clone(),
                    })
                }
                _ => None,
            },
            SourceKind::Schedule => Some(Route::Scheduled),
            SourceKind::Knowledge => Some(Route::Knowledge),
            SourceKind::Plugin => None,
        };
        if let Some(route) = route {
            self.navigation
                .update(cx, |navigation, cx| navigation.navigate(route, cx));
        }
        cx.notify();
    }

    fn selected_item(&self) -> Option<InboxItem> {
        let key = self.selected.as_deref()?;
        self.state.items().into_iter().find(|item| item.key == key)
    }

    /// 当前渲染出的可见事项顺序：待处理在前，已完成在其后（折叠时隐藏）。
    fn visible_items(&self, items: &[InboxItem]) -> Vec<InboxItem> {
        let filtered = filter_items(items, self.filter, &self.query);
        let mut visible: Vec<InboxItem> = filtered
            .iter()
            .filter(|item| item.status != InboxStatus::Done)
            .cloned()
            .collect();
        if !self.done_collapsed {
            visible.extend(
                filtered
                    .into_iter()
                    .filter(|item| item.status == InboxStatus::Done),
            );
        }
        visible
    }

    fn on_action(&mut self, action: InboxAction, window: &mut Window, cx: &mut Context<Self>) {
        match action {
            InboxAction::ToggleSearch => {
                self.search_open = !self.search_open;
                if !self.search_open {
                    self.query.clear();
                } else {
                    window.focus(&self.search_focus, cx);
                }
            }
            InboxAction::SetFilter(filter) => {
                self.filter = filter;
            }
            InboxAction::ToggleDone => {
                self.done_collapsed = !self.done_collapsed;
            }
            InboxAction::SelectItem(index) => {
                let items = self.state.items();
                let visible = self.visible_items(&items);
                if let Some(item) = visible.get(index) {
                    self.toggle(item);
                }
            }
            InboxAction::MarkAllSeen => {
                let items = self.state.items();
                let visible = filter_items(&items, self.filter, &self.query);
                self.state.mark_all_seen(&visible);
            }
            InboxAction::OpenSelected => {
                if let Some(item) = self.selected_item() {
                    self.follow(&item, cx);
                }
                return;
            }
            InboxAction::MarkSelectedSeen => {
                if let Some(item) = self.selected_item() {
                    self.state.mark_seen(&item);
                }
            }
            InboxAction::ResolveSelected(decision) => {
                if let Some(item) = self.selected_item() {
                    let decision = match decision {
                        InboxDecisionKind::Once => InboxDecision::Once,
                        InboxDecisionKind::Always => InboxDecision::Always,
                        InboxDecisionKind::Reject => InboxDecision::Reject,
                        InboxDecisionKind::Dismissed => InboxDecision::Dismissed,
                    };
                    self.resolve(&item, decision);
                }
            }
            InboxAction::DeleteSelected => {
                if let Some(item) = self.selected_item() {
                    self.effects
                        .push(InboxEffect::Delete { item: item.clone() });
                    self.state.remove(&item);
                    if self.selected.as_deref() == Some(item.key.as_str()) {
                        self.selected = None;
                    }
                }
            }
        }
        cx.notify();
    }

    fn on_search_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        if event.keystroke.key.eq_ignore_ascii_case("escape") {
            if self.query.is_empty() {
                self.search_open = false;
            } else {
                self.query.clear();
            }
            cx.notify();
            return;
        }
        if ui::module::edit_query(&mut self.query, event) {
            cx.notify();
        }
    }
}

impl Render for Screen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::from_appearance(window.appearance());
        let items = self.state.items();
        let now = now_millis();
        let pending_count = items
            .iter()
            .filter(|item| item.status != InboxStatus::Done)
            .count();
        let filtered = filter_items(&items, self.filter, &self.query);
        let unread = self.state.unread_count(&filtered);

        let raw_groups = self.raw_groups(&items);
        let flat_items: Vec<&InboxItem> = raw_groups
            .iter()
            .flat_map(|group| group.items.iter())
            .collect();
        let answer_rows: Vec<Vec<InboxFactView>> = flat_items
            .iter()
            .map(|item| {
                if self.selected.as_deref() != Some(item.key.as_str()) {
                    return Vec::new();
                }
                item.resolution
                    .as_ref()
                    .map(|resolution| {
                        resolution
                            .answers
                            .iter()
                            .map(|answer| InboxFactView {
                                label: &answer.label,
                                value: &answer.value,
                            })
                            .collect()
                    })
                    .unwrap_or_default()
            })
            .collect();

        let mut flat_index = 0usize;
        let item_views: Vec<Vec<InboxItemView<'_>>> = raw_groups
            .iter()
            .map(|group| {
                group
                    .items
                    .iter()
                    .map(|item| {
                        let current = flat_index;
                        flat_index += 1;
                        let expanded = self.selected.as_deref() == Some(item.key.as_str());
                        let answers = &answer_rows[current];
                        let resolution =
                            item.resolution
                                .as_ref()
                                .map(|resolution| InboxResolutionView {
                                    decision_label: resolution.decision.label(),
                                    at: resolution.at,
                                    answers: answers.as_slice(),
                                });
                        let detail = InboxDetailItemView {
                            kind: item_kind_view(item.kind),
                            status: item_status_view(item.status),
                            summary: &item.summary,
                            source_label: source_label(item),
                            created_at: item.created_at,
                            resolution,
                            can_delete_history: self.state.history(item),
                        };
                        InboxItemView {
                            key: &item.key,
                            title: &item.title,
                            source_label: source_label(item),
                            created_at: item.created_at,
                            status: item_status_view(item.status),
                            status_label: item.status.label(),
                            expanded,
                            unread: self.state.unread(item),
                            detail,
                        }
                    })
                    .collect()
            })
            .collect();

        let group_views: Vec<InboxGroupView<'_>> = raw_groups
            .iter()
            .zip(&item_views)
            .map(|(group, items)| InboxGroupView {
                header: group.header,
                items: items.as_slice(),
            })
            .collect();

        let empty = if raw_groups.is_empty() {
            Some(if items.is_empty() {
                if self.loading {
                    InboxEmptyView::Loading
                } else {
                    InboxEmptyView::NoItems
                }
            } else {
                InboxEmptyView::NoMatches
            })
        } else {
            None
        };

        let view = InboxView {
            now,
            pending_count,
            unread_count: unread,
            query: &self.query,
            search_open: self.search_open,
            search_focus: &self.search_focus,
            filter: self.filter,
            groups: &group_views,
            empty,
        };
        let this = cx.weak_entity();
        let on_action = move |action: InboxAction, window: &mut Window, cx: &mut gpui::App| {
            let _ = this.update(cx, |this, cx| this.on_action(action, window, cx));
        };
        let on_search_key = cx.listener(|this, event: &KeyDownEvent, _, cx| {
            this.on_search_key(event, cx);
        });
        let on_search_click = cx.listener(|this, _: &ClickEvent, window, cx| {
            window.focus(&this.search_focus, cx);
        });

        super::view::render(&theme, &view, on_action, on_search_key, on_search_click)
    }
}

struct RawGroup {
    header: InboxGroupHeaderView<'static>,
    items: Vec<InboxItem>,
}

impl Screen {
    fn raw_groups(&self, items: &[InboxItem]) -> Vec<RawGroup> {
        let (pending, done): (Vec<_>, Vec<_>) = filter_items(items, self.filter, &self.query)
            .into_iter()
            .partition(|item| item.status != InboxStatus::Done);
        let mut groups = Vec::new();
        if !pending.is_empty() {
            groups.push(RawGroup {
                header: InboxGroupHeaderView {
                    title: "待处理",
                    count: pending.len(),
                    collapsible: false,
                    expanded: true,
                },
                items: pending,
            });
        }
        if !done.is_empty() {
            let count = done.len();
            let items = if self.done_collapsed {
                Vec::new()
            } else {
                done
            };
            groups.push(RawGroup {
                header: InboxGroupHeaderView {
                    title: "已完成",
                    count,
                    collapsible: true,
                    expanded: !self.done_collapsed,
                },
                items,
            });
        }
        groups
    }
}

fn item_kind_view(kind: InboxKind) -> InboxItemKind {
    match kind {
        InboxKind::Question => InboxItemKind::Question,
        InboxKind::Approval => InboxItemKind::Approval,
        InboxKind::Failure => InboxItemKind::Failure,
        InboxKind::Output => InboxItemKind::Output,
        InboxKind::Result => InboxItemKind::Result,
    }
}

fn item_status_view(status: InboxStatus) -> InboxItemStatus {
    match status {
        InboxStatus::Pending => InboxItemStatus::Pending,
        InboxStatus::Done => InboxItemStatus::Done,
        InboxStatus::Failed => InboxItemStatus::Failed,
    }
}

fn source_label(item: &InboxItem) -> &str {
    item.source.name.as_deref().unwrap_or(&item.source.id)
}

fn now_millis() -> i64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}
