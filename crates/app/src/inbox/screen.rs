// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 收件箱屏幕：左侧按状态分组的列表，右侧显示选中事项的事实与可执行操作。
//! 对应 Electron `packages/app/src/inbox/{route,detail}.tsx`。
//!
//! 视觉组件位于 [`ui::inbox`]，这里保留实体状态、数据投影与动作接线。

use gpui::{Context, Entity, Render, Subscription, Window, prelude::*};

use ui::inbox::{
    InboxAction, InboxDecisionKind, InboxDetailItemView, InboxDetailView, InboxEmptyView,
    InboxFactView, InboxFilterView, InboxGroupHeaderView, InboxGroupView, InboxItemKind,
    InboxItemStatus, InboxItemView, InboxListView, InboxResolutionView, InboxView,
};
use ui::theme::Theme;

use crate::navigation::{Navigation, Route};

use super::model::{
    INBOX_FILTERS, InboxAction as InboxModelAction, InboxDecision, InboxFilter, InboxItem,
    InboxKind, InboxState, InboxStatus, SourceKind, done_items, filter_items, pending_items,
};

/// 收件箱屏幕实体。主 agent 在路由分发处用 [`Screen::new`] 创建并按需渲染。
pub struct Screen {
    navigation: Entity<Navigation>,
    _navigation_sub: Subscription,
    pub state: InboxState,
    /// 当前展开或选中的事项键。
    pub selected: Option<String>,
    pub filter: InboxFilter,
    pub query: String,
    pub done_collapsed: bool,
    pub loading: bool,
}

impl Screen {
    pub fn new(cx: &mut Context<Self>, navigation: Entity<Navigation>) -> Self {
        let subscription = cx.observe(&navigation, |_, _, cx| cx.notify());
        Self {
            navigation,
            _navigation_sub: subscription,
            state: InboxState::new(),
            selected: None,
            filter: InboxFilter::All,
            query: String::new(),
            done_collapsed: false,
            loading: false,
        }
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

    /// 选中一项并标记已读。
    fn toggle(&mut self, item: &InboxItem) {
        if self.selected.as_deref() == Some(item.key.as_str()) {
            self.selected = None;
            return;
        }
        self.selected = Some(item.key.clone());
        self.state.mark_seen(item);
    }

    fn resolve(&mut self, item: &InboxItem, decision: InboxDecision) {
        self.state.resolve(item, decision, vec![], now_millis());
    }

    /// 跟随来源打开对应页面；插件消息由插件自己的内容页处理。
    fn follow(&mut self, item: &InboxItem, cx: &mut Context<Self>) {
        let route = match &item.source.kind {
            SourceKind::Session => match &item.action {
                InboxModelAction::Permission { session_id, .. }
                | InboxModelAction::Form { session_id, .. }
                | InboxModelAction::OpenSession { session_id } => {
                    let server = item
                        .key
                        .split('\0')
                        .next()
                        .unwrap_or_default()
                        .to_string();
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
        self.state
            .items()
            .into_iter()
            .find(|item| item.key == key)
    }

    /// 当前筛选与搜索词下渲染出的可见事项顺序。
    fn visible_items(&self, items: &[InboxItem]) -> Vec<InboxItem> {
        match self.filter {
            InboxFilter::All => {
                let mut visible = pending_items(items, &self.query);
                visible.extend(done_items(items, &self.query));
                visible
            }
            filter => filter_items(items, filter, &self.query),
        }
    }

    fn on_action(&mut self, action: InboxAction, cx: &mut Context<Self>) {
        match action {
            InboxAction::SelectFilter(index) => {
                let Some(filter) = INBOX_FILTERS.get(index).copied() else {
                    return;
                };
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
                self.state.mark_all_seen(&items);
            }
            InboxAction::OpenScheduled => {
                self.navigation
                    .update(cx, |navigation, cx| navigation.navigate(Route::Scheduled, cx));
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
                    self.state.remove(&item);
                    if self.selected.as_deref() == Some(item.key.as_str()) {
                        self.selected = None;
                    }
                }
            }
        }
        cx.notify();
    }

    fn item_view<'a>(&'a self, item: &'a InboxItem) -> InboxItemView<'a> {
        InboxItemView {
            key: &item.key,
            kind_label: item.kind.label(),
            title: &item.title,
            summary: &item.summary,
            source_label: source_label(item),
            created_at: item.created_at,
            status: item_status_view(item.status),
            status_label: item.status.label(),
            selected: self.selected.as_deref() == Some(item.key.as_str()),
            unread: self.state.unread(item),
        }
    }
}

impl Render for Screen {
    fn render(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = Theme::from_appearance(window.appearance());
        let items = self.state.items();
        let now = now_millis();
        let pending_count = items
            .iter()
            .filter(|item| item.status != InboxStatus::Done)
            .count();
        let unread = self.state.unread_count(&items);

        let filters: Vec<InboxFilterView<'_>> = INBOX_FILTERS
            .iter()
            .map(|filter| InboxFilterView {
                label: filter.label(),
                selected: *filter == self.filter,
            })
            .collect();

        let raw_groups = self.raw_groups(&items);
        let item_views: Vec<Vec<InboxItemView<'_>>> = raw_groups
            .iter()
            .map(|group| {
                group
                    .items
                    .iter()
                    .map(|item| self.item_view(item))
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

        let selected_item = self
            .selected
            .as_deref()
            .and_then(|key| items.iter().find(|item| item.key == key));
        let answers: Vec<InboxFactView<'_>> = selected_item
            .and_then(|item| item.resolution.as_ref())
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
            .unwrap_or_default();
        let detail_item = selected_item.map(|item| InboxDetailItemView {
            kind: item_kind_view(item.kind),
            kind_label: item_kind_label(item),
            status: item_status_view(item.status),
            status_label: item.status.label(),
            title: &item.title,
            summary: &item.summary,
            source_label: source_label(item),
            created_at: item.created_at,
            resolution: item.resolution.as_ref().map(|resolution| InboxResolutionView {
                decision_label: resolution.decision.label(),
                at: resolution.at,
                answers: &answers,
            }),
            can_delete_history: self.state.history(item),
        });

        let view = InboxView {
            now,
            pending_count,
            unread_count: unread,
            query: &self.query,
            filters: &filters,
            list: InboxListView {
                groups: &group_views,
                empty,
            },
            detail: InboxDetailView { item: detail_item },
        };
        let this = cx.weak_entity();
        ui::inbox::render(&theme, &view, move |action, _window, cx| {
            let _ = this.update(cx, |this, cx| this.on_action(action, cx));
        })
    }
}

struct RawGroup<'a> {
    header: Option<InboxGroupHeaderView<'a>>,
    items: Vec<InboxItem>,
}

impl Screen {
    fn raw_groups(&self, items: &[InboxItem]) -> Vec<RawGroup<'static>> {
        match self.filter {
            InboxFilter::All => {
                let pending = pending_items(items, &self.query);
                let done = done_items(items, &self.query);
                let mut groups = Vec::new();
                if !pending.is_empty() {
                    groups.push(RawGroup {
                        header: Some(InboxGroupHeaderView {
                            title: "待处理",
                            count: pending.len(),
                            collapsible: false,
                        }),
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
                        header: Some(InboxGroupHeaderView {
                            title: "已完成",
                            count,
                            collapsible: true,
                        }),
                        items,
                    });
                }
                groups
            }
            filter => {
                let items = filter_items(items, filter, &self.query);
                if items.is_empty() {
                    Vec::new()
                } else {
                    vec![RawGroup {
                        header: None,
                        items,
                    }]
                }
            }
        }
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
    item.source
        .name
        .as_deref()
        .unwrap_or(&item.source.id)
}

fn item_kind_label(item: &InboxItem) -> &'static str {
    if item.source.kind == SourceKind::Plugin {
        "插件"
    } else {
        item.kind.label()
    }
}

fn now_millis() -> i64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}
