// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 会话屏幕：Vulkara 客户端的会话对话页。
//!
//! 本模块是 `packages/app/src/session/**` 的 Rust/GPUI 对应实现，对外只暴露
//! [`Screen`] 与各子模块的公开模型，接线方（`root.rs`）只需构造 [`Screen`] 并
//! 把内核事件通过 [`Screen::push_event`] 送入即可。
//!
//! 子模块职责：
//! - [`model`]：会话状态、时间线模型与 [`protocol::event::Event`] 的应用；
//! - [`timeline`]：滚动跟随状态机与时间线视图投影；
//! - [`header`]：会话头状态、标题与操作投影；
//! - [`requests`]：权限、问题、网页搜索与 MCP 征询的停靠和自动审批状态机；
//! - [`commands`]：命令列表、斜杠别名与可用性规则。
//!
//! 视觉组件位于 [`crate::session::view`]；本模块只负责模型、状态机、投影与回调接线。

pub mod answer;
pub mod commands;
pub mod header;
pub mod model;
pub mod queue;
pub mod requests;
pub mod timeline;
pub(crate) mod view;

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::rc::Rc;

use gpui::{
    App, Bounds, ClickEvent, ClipboardItem, Context, Entity, EntityInputHandler, FocusHandle,
    FollowMode, IntoElement, KeyDownEvent, ListAlignment, ListScrollEvent, ListState, Pixels,
    Render, UTF16Selection, Window, div, point, prelude::*, px,
};
use protocol::event::Event;
use protocol::form::FormInfo;
use protocol::id::{FormId, MessageId, PermissionId, SessionId};
use protocol::message::SessionMessagesResponse;
use protocol::permission::PermissionReply;
use protocol::queue::{QueueDelivery, QueueInfo};
use protocol::session::SessionSnapshot;
use theme::Theme;
use ui::markdown::MarkdownDocs;
use ui::widgets::{
    self, ScrollBarDrag, ScrollBarEvent, ScrollMetrics, SelectionEvent, SelectionHandle,
    TextInputKey, TextInputState, handle_text_input_key, marked_utf16_range, select_utf16_range,
    utf16_selection, utf16_text_for_range,
};

use crate::navigation::{Navigation, Route};
use crate::session::view::queue::{QueueAction, QueueRowView};
use crate::session::view::requests::{DockAction, PermissionReplyView, QuestionInput};
use crate::shell::layout::MainView;

use self::answer::{AnswerAction, AnswerIndex, AnswerRows, AnswerView, RowPatch, RowSplice};
use self::commands::{CommandAction, CommandContext, CommandId};
use self::model::{MessagePart, SessionModel};
use self::queue::QueueRow;
use self::requests::{
    AutoApproveEffect, AutoApproveEvent, FormReply, PermissionDecision, RequestDock,
};

/// 每次向前翻页加载的历史消息条数。
pub const OLDER_PAGE_LIMIT: u32 = 100;

/// 列表预渲染视口上下额外的测量范围，避免快速滚动时闪白。
const LIST_OVERDRAW: f32 = 480.0;

/// 回答页滚动条的实时度量：视口高度、滚动范围与距顶部偏移。
fn answer_scroll_metrics(list: &ListState) -> ScrollMetrics {
    ScrollMetrics {
        viewport: f32::from(list.viewport_bounds().size.height),
        max: f32::from(list.max_offset_for_scrollbar().y).max(0.),
        offset: (-f32::from(list.scroll_px_offset_for_scrollbar().y)).max(0.),
    }
}

/// 需要交给 runtime、导航或剪贴板层处理的输出。
///
/// 本模块只维护会话状态与界面；所有网络请求（权限答复、表单答复）和
/// 壳层动作都通过 [`Screen::drain_outgoing`] 交给接线方消费。
#[derive(Clone, Debug, PartialEq)]
pub enum Outgoing {
    /// 权限答复，对应 `permission.reply`。
    Permission(PermissionDecision),
    /// 自动审批的非回复效果：安排或取消重试定时器；回复本身会转为 [`Outgoing::Permission`]。
    AutoApprove {
        request_id: PermissionId,
        effect: AutoApproveEffect,
    },
    /// 表单答复，对应 `form.reply`。
    Form(FormReply),
    /// 取消正在等待答复的表单，对应 `form.cancel`。
    FormCancel {
        session_id: SessionId,
        form_id: FormId,
    },
    /// 修改队列条目的投递方式。
    QueueUpdate {
        session_id: SessionId,
        queue_id: MessageId,
        delivery: QueueDelivery,
    },
    /// 取消队列条目。
    QueueCancel {
        session_id: SessionId,
        queue_id: MessageId,
    },
    /// 需要 runtime 执行的会话命令；未接入后端的命令已在可用性层禁用。
    Command(CommandId),
    /// 需要壳层执行的文本复制。
    CopyText(String),
    /// 请求加载更早的一页消息，携带所属会话与分页游标。
    LoadOlder {
        session_id: SessionId,
        cursor: String,
    },
}

/// 会话屏幕实体，挂载在 `root.rs` 的路由分支中。
pub struct Screen {
    navigation: Entity<Navigation>,
    model: SessionModel,
    queue: Vec<QueueRow>,
    dock: RequestDock,
    list_state: ListState,
    /// 与当前投影配对的虚拟列表行计划。
    rows: Rc<RefCell<AnswerRows>>,
    selection: SelectionHandle,
    focus_handle: FocusHandle,
    /// 问题卡片自定义答案输入框的焦点与编辑状态。
    question_focus: FocusHandle,
    question_custom_state: TextInputState,
    /// 缓存的时间线投影结果；共享给列表项渲染闭包避免复制。
    projected: Option<Rc<timeline::ProjectedTimeline>>,
    /// 与投影配对构建的折叠与条目索引。
    projected_index: Option<Rc<AnswerIndex>>,
    /// 投影结果对应的模型修订号。
    projected_revision: Option<u64>,
    fold_overrides: Rc<HashMap<String, bool>>,
    open_groups: Rc<HashMap<String, bool>>,
    open_rows: Rc<HashSet<String>>,
    /// 回答页内部固定滚动框的状态，按稳定键跨帧复用滚动位置与跟随开关。
    answer_scrolls: Rc<RefCell<HashMap<String, Rc<answer::ScrollState>>>>,
    /// 回答页滚动条的拖动状态。
    answer_scrollbar: ScrollBarDrag,
    /// 按稳定键跨帧复用的 Markdown 文档状态。
    docs: Rc<MarkdownDocs>,
    /// 按消息修订号复用的消息投影缓存。
    message_cache: timeline::MessageCache,
    pinned: bool,
    auto_approve: bool,
    outgoing: Vec<Outgoing>,
    auto_run: u64,
    main_view: MainView,
}

impl Screen {
    /// 创建会话屏幕；初始为空会话，后续由 `push_event` 或 `load_snapshot` 填充。
    pub fn new(
        cx: &mut gpui::Context<Self>,
        navigation: gpui::Entity<crate::navigation::Navigation>,
    ) -> Self {
        let list_state = ListState::new(0, ListAlignment::Top, px(LIST_OVERDRAW));
        list_state.set_follow_mode(FollowMode::Tail);
        let weak = cx.weak_entity();
        list_state.set_scroll_handler(move |event, _window, cx| {
            let _ = weak.update(cx, |screen, cx| {
                screen.on_list_scroll(event);
                cx.notify();
            });
        });
        Self {
            navigation,
            model: SessionModel::new(),
            queue: Vec::new(),
            dock: RequestDock::new(),
            list_state,
            rows: Rc::new(RefCell::new(AnswerRows::default())),
            selection: SelectionHandle::new(),
            focus_handle: cx.focus_handle(),
            question_focus: cx.focus_handle(),
            question_custom_state: TextInputState::at_end(0),
            projected: None,
            projected_index: None,
            projected_revision: None,
            fold_overrides: Rc::new(HashMap::new()),
            open_groups: Rc::new(HashMap::new()),
            open_rows: Rc::new(HashSet::new()),
            answer_scrolls: Rc::new(RefCell::new(HashMap::new())),
            answer_scrollbar: ScrollBarDrag::default(),
            docs: Rc::new(MarkdownDocs::new()),
            message_cache: timeline::MessageCache::default(),
            pinned: false,
            auto_approve: false,
            outgoing: Vec::new(),
            auto_run: 0,
            main_view: MainView::Chat,
        }
    }

    /// 当前主区域视图：对话或上下文。
    pub fn main_view(&self) -> &MainView {
        &self.main_view
    }

    /// 切换主区域视图。
    pub fn set_main_view(&mut self, view: MainView, cx: &mut Context<Self>) {
        if self.main_view == view {
            return;
        }
        self.main_view = view;
        cx.notify();
    }

    /// 当前会话所属的导航实体。
    pub fn navigation(&self) -> &Entity<Navigation> {
        &self.navigation
    }

    /// 只读会话模型。
    pub fn model(&self) -> &SessionModel {
        &self.model
    }

    /// 只读请求停靠模型。
    pub fn dock(&self) -> &RequestDock {
        &self.dock
    }

    /// 可写请求停靠模型；用于外部接入 `form.*`、自动审批事件。
    pub fn dock_mut(&mut self) -> &mut RequestDock {
        &mut self.dock
    }

    /// 用服务端表单清单替换停靠中的待处理表单。
    pub fn replace_forms(&mut self, forms: Vec<FormInfo>) {
        self.dock.replace_forms(forms);
    }

    /// 用服务端返回的队列列表替换本地队列。
    pub fn set_queue(&mut self, session_id: &SessionId, items: Vec<QueueInfo>) {
        self.queue = queue::rows(items, session_id);
    }

    /// 应用一条内核事件；同时同步请求停靠、自动审批与滚动跟随。
    pub fn push_event(&mut self, event: &Event) {
        self.model.apply(event);
        match event {
            Event::PermissionRequested { request } => {
                if self
                    .model
                    .pending_permissions()
                    .iter()
                    .any(|item| item.id == request.id)
                {
                    self.dock.on_permission_requested(request.clone());
                    if self.auto_approve {
                        self.auto_run += 1;
                        let run_id = format!("auto-{}", self.auto_run);
                        let effects = self.dock.approve_pending(&run_id);
                        self.push_auto_effects(effects);
                    }
                }
            }
            Event::PermissionResolved { request_id, .. } => {
                // `permission.resolved` 是权限回复的结果事件：先让停靠移除请求并
                // 经 `Resolved` 迁移清理自动审批状态（如取消等待中的重试）。
                for effect in self.dock.on_permission_resolved(request_id) {
                    self.outgoing.push(Outgoing::AutoApprove {
                        request_id: request_id.clone(),
                        effect,
                    });
                }
            }
            Event::FormCreated { form } => {
                if self.model.session_id().is_none_or(|id| id == &form.session_id) {
                    self.dock.on_form_created(form.clone());
                }
            }
            Event::FormReplied { id, session_id, .. } => {
                if self.model.session_id().is_none_or(|current| current == session_id) {
                    self.dock.on_form_replied(id);
                }
            }
            Event::FormCancelled { id, session_id } => {
                if self.model.session_id().is_none_or(|current| current == session_id) {
                    self.dock.on_form_cancelled(id);
                }
            }
            Event::QueueEnqueued {
                session_id,
                queue_id,
                item,
            } => {
                if self.model.session_id().is_none_or(|current| current == session_id) {
                    self.queue.retain(|row| &row.id != queue_id);
                    self.queue.push(QueueRow {
                        id: queue_id.clone(),
                        item: item.clone(),
                    });
                }
            }
            Event::QueueCancelled {
                session_id,
                queue_id,
            }
            | Event::QueueDelivered {
                session_id,
                queue_id,
            } => {
                if self.model.session_id().is_none_or(|current| current == session_id) {
                    self.queue.retain(|row| &row.id != queue_id);
                }
            }
            Event::QueueDeliveryChanged {
                session_id,
                queue_id,
                delivery,
            } => {
                if self.model.session_id().is_none_or(|current| current == session_id) {
                    if let Some(row) = self.queue.iter_mut().find(|row| &row.id == queue_id) {
                        row.set_delivery(*delivery);
                    }
                }
            }
            // 其余事件只影响时间线模型，由 `model.apply` 收敛，不涉及停靠或审批状态。
            Event::SessionCreated { .. }
            | Event::MessageAppended { .. }
            | Event::TurnStarted { .. }
            | Event::AssistantDelta { .. }
            | Event::ToolStarted { .. }
            | Event::ToolCompleted { .. }
            | Event::TurnCompleted { .. }
            | Event::TurnFailed { .. }
            | Event::TurnCancelled { .. }
            | Event::ExecutionStarted { .. }
            | Event::ExecutionSucceeded { .. }
            | Event::ExecutionFailed { .. }
            | Event::ExecutionInterrupted { .. }
            | Event::StepStarted { .. }
            | Event::StepEnded { .. }
            | Event::StepFailed { .. }
            | Event::TextStarted { .. }
            | Event::TextDelta { .. }
            | Event::TextEnded { .. }
            | Event::ReasoningStarted { .. }
            | Event::ReasoningDelta { .. }
            | Event::ReasoningEnded { .. }
            | Event::ToolInputStarted { .. }
            | Event::ToolInputDelta { .. }
            | Event::ToolInputEnded { .. }
            | Event::ToolCalled { .. }
            | Event::ToolSuccess { .. }
            | Event::ToolFailed { .. }
            | Event::RetryScheduled { .. }
            | Event::ConfigUpdated {}
            | Event::ProviderUpdated {}
            | Event::ModelUpdated {}
            | Event::CredentialUpdated {}
            | Event::CredentialSwitched { .. }
            | Event::PluginUpdated {}
            | Event::IntegrationUpdated {} => {}
        }
    }

    /// 载入会话快照（尾部消息窗口与元信息）；会重置本地时间线视图。
    pub fn load_snapshot(&mut self, snapshot: &SessionSnapshot) {
        self.model = SessionModel::from_snapshot(snapshot);
        self.queue.clear();
        let auto_approve = self.auto_approve;
        self.dock = RequestDock::new();
        self.dock.set_auto_approve(auto_approve);
        self.reset_answer_state();
        self.outgoing.clear();
        self.list_state.reset(0);
        self.list_state.set_follow_mode(FollowMode::Tail);
    }

    /// 把一页更早的历史拼到时间线顶部；幂等丢弃不属于当前窗口的旧页。
    pub fn apply_messages_page(
        &mut self,
        cursor: Option<String>,
        response: SessionMessagesResponse,
    ) {
        let Some(cursor) = cursor else {
            return;
        };
        if !self.model.accepts_older_cursor(&cursor) {
            return;
        }
        let exhausted =
            response.data.len() < OLDER_PAGE_LIMIT as usize || response.cursor.next.is_none();
        let next_cursor = response.cursor.next;
        let mut messages = response.data;
        // 服务端按展示顺序返回（最新在前），窗口模型统一按时间正序持有。
        messages.reverse();
        self.model
            .prepend_messages(&messages, next_cursor, exhausted);
    }

    /// 加载更早历史失败后释放占位，允许再次触发；过期失败事件直接忽略。
    pub fn fail_messages_page(&mut self, cursor: Option<String>) {
        let Some(cursor) = cursor else {
            return;
        };
        if self.model.accepts_older_cursor(&cursor) {
            self.model.cancel_load_older();
        }
    }

    /// 用户滚动到顶部附近时按游标请求更早的一页；跟随尾部时不自动翻页。
    fn on_list_scroll(&mut self, event: &ListScrollEvent) {
        if event.count == 0
            || event.is_following_tail
            || !event.is_scrolled
            || event.visible_range.start > 2
        {
            return;
        }
        self.request_older();
    }

    /// 拖动回答页滚动条：拖动期间冻结内容总高度，避免测量结果让拇指跳动。
    fn scroll_answers(&mut self, event: ScrollBarEvent) {
        let release = matches!(event, ScrollBarEvent::Release { .. });
        if !release && !self.list_state.is_scrollbar_dragging() {
            self.list_state.scrollbar_drag_started();
        }
        self.list_state
            .set_offset_from_scrollbar(point(px(0.), px(-event.offset())));
        if release {
            self.list_state.scrollbar_drag_ended();
        }
    }

    fn request_older(&mut self) -> bool {
        let Some(session_id) = self.model.session_id().cloned() else {
            return false;
        };
        let Some(cursor) = self.model.begin_load_older() else {
            return false;
        };
        self.outgoing
            .push(Outgoing::LoadOlder { session_id, cursor });
        true
    }

    /// 取走所有待外部处理的输出。
    pub fn drain_outgoing(&mut self) -> Vec<Outgoing> {
        std::mem::take(&mut self.outgoing)
    }

    /// 切换置顶状态。
    pub fn set_pinned(&mut self, pinned: bool) {
        self.pinned = pinned;
    }

    /// 切换自动审批并立即处理当前待审批的权限请求。
    pub fn set_auto_approve(&mut self, enabled: bool) {
        self.auto_approve = enabled;
        let effects = self.dock.set_auto_approve(enabled);
        self.push_auto_effects(effects);
        if enabled {
            self.auto_run += 1;
            let run_id = format!("auto-{}", self.auto_run);
            let effects = self.dock.approve_pending(&run_id);
            self.push_auto_effects(effects);
        }
    }

    /// 由当前模型与界面状态派生命令可用性上下文。
    pub fn command_context(&self) -> CommandContext {
        CommandContext {
            session_id: self.model.session_id().cloned(),
            // 协议 `SessionInfo` 尚未携带 project_id，接入后在此补上。
            project_id: None,
            visible_user_messages: self.model.visible_user_messages().count(),
            revert_message_id: self
                .model
                .revert_message_id
                .as_ref()
                .map(|id| id.as_str().to_owned()),
            blocking_background: self.model.is_busy(),
            auto_approve: self.auto_approve,
            pinned: self.pinned,
        }
    }

    /// 把自动审批事件交给停靠模型，并返回需要外层驱动执行的效果。
    ///
    /// 接线方在 `permission.reply` 成功后送回 [`AutoApproveEvent::ReplySucceeded`]，
    /// 失败送回 [`AutoApproveEvent::ReplyFailed`]，定时器到点送回
    /// [`AutoApproveEvent::RetryDue`]。
    pub fn apply_auto_event(
        &mut self,
        request_id: &PermissionId,
        event: &AutoApproveEvent,
    ) -> Vec<Outgoing> {
        self.dock
            .apply_auto_event(request_id, event)
            .into_iter()
            .filter_map(|effect| self.auto_outgoing(request_id, effect))
            .collect()
    }

    fn push_auto_effects(&mut self, effects: Vec<(PermissionId, AutoApproveEffect)>) {
        for (request_id, effect) in effects {
            if let Some(outgoing) = self.auto_outgoing(&request_id, effect) {
                self.outgoing.push(outgoing);
            }
        }
    }

    fn auto_outgoing(
        &self,
        request_id: &PermissionId,
        effect: AutoApproveEffect,
    ) -> Option<Outgoing> {
        match effect {
            AutoApproveEffect::Reply { session_id, .. } => {
                Some(Outgoing::Permission(PermissionDecision {
                    session_id,
                    request_id: request_id.clone(),
                    reply: PermissionReply::Once,
                }))
            }
            // 回复失败后的重试定时器需要后端回传权限回复结果事件才能驱动；
            // 接线前不产生输出，避免根视图落入未接入报错分支。
            AutoApproveEffect::ScheduleRetry { .. } => None,
            effect => Some(Outgoing::AutoApprove {
                request_id: request_id.clone(),
                effect,
            }),
        }
    }

    /// 执行一条前端已支持的会话命令；禁用或未接入的命令直接忽略。
    pub fn handle_command(&mut self, id: CommandId, cx: &mut Context<Self>) {
        let context = self.command_context();
        let Some(action) = commands::select(id, &context) else {
            return;
        };
        match action {
            CommandAction::NewSession => {
                self.navigation.update(cx, |navigation, cx| {
                    navigation.navigate(Route::NewSession { draft_id: None }, cx);
                });
            }
            CommandAction::ClearScreen => {
                self.model.clear_screen();
                self.reset_answer_state();
                self.list_state.reset(0);
                self.list_state.set_follow_mode(FollowMode::Tail);
            }
            CommandAction::ToggleAutoApprove => {
                let enabled = !self.auto_approve;
                self.set_auto_approve(enabled);
            }
            CommandAction::TogglePin => {
                self.pinned = !self.pinned;
            }
            CommandAction::CopySessionId => {
                if let Some(session_id) = self.model.session_id() {
                    self.outgoing
                        .push(Outgoing::CopyText(session_id.as_str().to_owned()));
                }
            }
            CommandAction::CopyProjectId => {
                if let Some(project_id) = context.project_id {
                    self.outgoing.push(Outgoing::CopyText(project_id));
                }
            }
            CommandAction::Compact => {
                self.outgoing.push(Outgoing::Command(CommandId::Compact));
            }
            CommandAction::Undo
            | CommandAction::Resend
            | CommandAction::Redo
            | CommandAction::MoveBackground
            | CommandAction::OpenFork
            | CommandAction::Export
            | CommandAction::FocusInput
            | CommandAction::PreviousMessage
            | CommandAction::NextMessage => {}
        }
    }

    /// 清空回答页的折叠与展开状态，并丢弃缓存的投影结果。
    fn reset_answer_state(&mut self) {
        self.projected = None;
        self.projected_index = None;
        self.projected_revision = None;
        self.fold_overrides = Rc::new(HashMap::new());
        self.open_groups = Rc::new(HashMap::new());
        self.open_rows = Rc::new(HashSet::new());
        self.answer_scrolls.borrow_mut().clear();
        self.docs.clear();
        self.message_cache.clear();
        self.rows.borrow_mut().clear();
    }

    /// 处理回答页上抛的动作；会改变条目高度的动作随后重测对应列表项。
    fn handle_answer_action(&mut self, action: AnswerAction) {
        match &action {
            AnswerAction::ToggleFold(key) => {
                let folded = self.fold_overrides.get(key).copied().unwrap_or(true);
                Rc::make_mut(&mut self.fold_overrides).insert(key.clone(), !folded);
            }
            AnswerAction::ToggleGroup { key, open } => {
                Rc::make_mut(&mut self.open_groups).insert(key.clone(), *open);
            }
            AnswerAction::ToggleRow(key) => {
                let rows = Rc::make_mut(&mut self.open_rows);
                if !rows.remove(key) {
                    rows.insert(key.clone());
                }
            }
            AnswerAction::Copy(text) => self.outgoing.push(Outgoing::CopyText(text.clone())),
            // 分叉会话尚无后端协议，不产生会落入根视图报错分支的命令输出。
            AnswerAction::Fork(_) => {}
        }
        if matches!(
            action,
            AnswerAction::ToggleFold(_)
                | AnswerAction::ToggleGroup { .. }
                | AnswerAction::ToggleRow(_)
        ) {
            self.rebuild_list_rows();
            self.remeasure_for_action(&action);
        }
    }

    /// 折叠或展开后按新状态重新生成行计划，并同步虚拟列表行数。
    fn rebuild_list_rows(&mut self) {
        let (Some(projected), Some(index)) = (self.projected.clone(), self.projected_index.clone())
        else {
            return;
        };
        let view = AnswerView {
            snapshot: &projected.snapshot,
            index: &index,
            fold_overrides: self.fold_overrides.as_ref(),
            open_groups: self.open_groups.as_ref(),
            open_rows: self.open_rows.as_ref(),
            now_ms: 0,
            viewport_height: 0.,
            scrolls: &self.answer_scrolls,
            docs: self.docs.as_ref(),
        };
        let patch = self
            .rows
            .borrow_mut()
            .update(&view, Some(&projected.snapshot), true);
        self.apply_row_patch(patch);
    }

    fn apply_row_patch(&self, patch: RowPatch) {
        let reset = matches!(patch.structural, Some(RowSplice::Reset(_)));
        match patch.structural {
            Some(RowSplice::Reset(count)) => self.list_state.reset(count),
            Some(RowSplice::Splice { range, count }) => self.list_state.splice(range, count),
            None => {}
        }
        if let Some(range) = patch.remeasure
            && !reset
            && !range.is_empty()
        {
            self.list_state.remeasure_items(range);
        }
    }

    /// 根据动作键找到受影响的顶层条目并标记重测，使展开/收起的高度变化生效。
    fn remeasure_for_action(&self, action: &AnswerAction) {
        let key = match action {
            AnswerAction::ToggleFold(key)
            | AnswerAction::ToggleGroup { key, .. }
            | AnswerAction::ToggleRow(key) => key,
            AnswerAction::Copy(_) | AnswerAction::Fork(_) => return,
        };
        let Some(index) = self.projected_index.as_ref() else {
            return;
        };
        let Some(position) = index.entry_index(key) else {
            return;
        };
        let range = self.rows.borrow().entry_range(position);
        if let Some(range) = range {
            self.list_state.remeasure_items(range);
        }
    }

    /// 选区快捷键：复制选中文本或全选回答内容。
    fn on_key_down(&mut self, event: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let modifiers = event.keystroke.modifiers;
        if !(modifiers.platform || modifiers.control) {
            return;
        }
        match event.keystroke.key.as_str() {
            "c" => {
                let text = if self.selection.is_select_all() {
                    self.projected
                        .as_ref()
                        .and_then(|projected| answer::collect_all_text(&projected.snapshot))
                } else {
                    self.selection.selected_text()
                };
                if let Some(text) = text {
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                    cx.stop_propagation();
                }
            }
            "a" => {
                if self.selection.select_all() {
                    cx.stop_propagation();
                    cx.notify();
                }
            }
            _ => {}
        }
    }

    /// 处理停靠控件动作：更新停靠状态并把需要外发的结果推入 `outgoing`。
    fn handle_dock_action(
        &mut self,
        action: DockAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match action {
            DockAction::Permission { request_id, reply } => {
                let request_id = PermissionId::new(request_id);
                let reply = match reply {
                    PermissionReplyView::Once => PermissionReply::Once,
                    PermissionReplyView::Always => PermissionReply::Always,
                    PermissionReplyView::Reject => PermissionReply::Reject,
                };
                if let Some(decision) = self.dock.decide_permission(&request_id, reply) {
                    self.outgoing.push(Outgoing::Permission(decision));
                }
                cx.notify();
            }
            DockAction::QuestionOption { field, value } => {
                if self.dock.select_question_option(field, &value) {
                    cx.notify();
                }
            }
            DockAction::QuestionCustom { field, on } => {
                if self.dock.toggle_question_custom(field, on) {
                    if on && field == self.dock.question.tab {
                        let count = self.question_custom_text().chars().count();
                        self.question_custom_state = TextInputState::at_end(count);
                        window.focus(&self.question_focus, cx);
                    }
                    cx.notify();
                }
            }
            DockAction::QuestionTab(delta) => {
                self.dock.shift_question_tab(delta);
                let count = self.question_custom_text().chars().count();
                self.question_custom_state = TextInputState::at_end(count);
                cx.notify();
            }
            DockAction::QuestionSubmit => {
                if let Some(reply) = self.dock.submit_question() {
                    self.outgoing.push(Outgoing::Form(reply));
                    cx.notify();
                }
            }
            DockAction::QuestionCancel => {
                if let Some(form) = self.dock.active_question() {
                    self.outgoing.push(Outgoing::FormCancel {
                        session_id: form.session_id.clone(),
                        form_id: form.id.clone(),
                    });
                    cx.notify();
                }
            }
            DockAction::WebSearchSelect(value) => {
                self.dock.select_websearch(value);
                cx.notify();
            }
            DockAction::WebSearchSubmit { .. } => {}
        }
    }

    fn handle_queue_action(&mut self, action: QueueAction) {
        let Some(session_id) = self.model.session_id().cloned() else {
            return;
        };
        match action {
            QueueAction::ToggleDelivery(id) => {
                let queue_id = MessageId::new(id);
                let Some(row) = self.queue.iter().find(|row| row.id == queue_id) else {
                    return;
                };
                let Some(delivery) = queue::toggle_delivery(row) else {
                    return;
                };
                self.outgoing.push(Outgoing::QueueUpdate {
                    session_id,
                    queue_id,
                    delivery,
                });
            }
            QueueAction::Cancel(id) => {
                self.outgoing.push(Outgoing::QueueCancel {
                    session_id,
                    queue_id: MessageId::new(id),
                });
            }
        }
    }

    fn question_custom_text(&self) -> &str {
        self.dock
            .question
            .current()
            .map_or("", |state| state.custom.as_str())
    }

    fn question_input_state(&self) -> TextInputState {
        let count = self.question_custom_text().chars().count();
        self.question_custom_state.clone().clamped(count)
    }

    /// 问题自定义答案输入框按键：Enter 提交当前输入，Escape 退出组合输入，
    /// 其余编辑与复制粘贴交给通用单行输入逻辑。
    pub(crate) fn question_custom_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let key = event.keystroke.key.to_lowercase();
        if key == "enter" || key == "escape" {
            self.question_custom_state.unmark();
            window.notify_text_input_changed(&self.question_focus);
            cx.notify();
            return true;
        }
        let mut updated = self.question_custom_text().to_owned();
        let mut state = self.question_input_state();
        let result = handle_text_input_key(&mut updated, &mut state, event, cx);
        if result == TextInputKey::Ignored {
            return false;
        }
        if result == TextInputKey::Edited {
            let tab = self.dock.question.tab;
            self.dock.set_question_custom(tab, updated);
        }
        let count = self.question_custom_text().chars().count();
        self.question_custom_state = state.clamped(count);
        cx.notify();
        true
    }

    fn apply_question_replacement(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        selected_utf16: Option<Range<usize>>,
        mark: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let tab = self.dock.question.tab;
        let mut updated = self.question_custom_text().to_owned();
        let mut state = self.question_input_state();
        state.apply_replacement(&mut updated, range_utf16, new_text, selected_utf16, mark);
        if self.dock.set_question_custom(tab, updated) {
            let count = self.question_custom_text().chars().count();
            self.question_custom_state = state.clamped(count);
        }
        window.notify_text_input_changed(&self.question_focus);
        window.notify_text_selection_changed(&self.question_focus);
        cx.notify();
    }
}

impl EntityInputHandler for Screen {
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        actual_range: &mut Option<Range<usize>>,
        window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        if !self.question_focus.is_focused(window) {
            return None;
        }
        Some(utf16_text_for_range(
            self.question_custom_text(),
            range_utf16,
            actual_range,
        ))
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        if !self.question_focus.is_focused(window) {
            return None;
        }
        Some(utf16_selection(
            self.question_custom_text(),
            &self.question_input_state(),
        ))
    }

    fn marked_text_range(
        &self,
        window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Range<usize>> {
        if !self.question_focus.is_focused(window) {
            return None;
        }
        marked_utf16_range(self.question_custom_text(), &self.question_input_state())
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.question_focus.is_focused(window) {
            return;
        }
        let had_mark = self.question_custom_state.marked_range().is_some();
        if had_mark {
            self.question_custom_state.unmark();
        }
        window.notify_text_input_changed(&self.question_focus);
        if had_mark {
            window.notify_text_selection_changed(&self.question_focus);
            cx.notify();
        }
    }

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.question_focus.is_focused(window) {
            return;
        }
        self.apply_question_replacement(range_utf16, new_text, None, false, window, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        new_selected_range: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.question_focus.is_focused(window) {
            return;
        }
        self.apply_question_replacement(
            range_utf16,
            new_text,
            new_selected_range,
            true,
            window,
            cx,
        );
    }

    fn bounds_for_range(
        &mut self,
        _range_utf16: Range<usize>,
        element_bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        Some(element_bounds)
    }

    fn character_index_for_point(
        &mut self,
        _point: gpui::Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        None
    }

    fn set_selected_text_range(
        &mut self,
        range_utf16: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.question_focus.is_focused(window) {
            return;
        }
        self.question_custom_state = select_utf16_range(
            self.question_custom_text(),
            &self.question_input_state(),
            range_utf16,
        );
        window.notify_text_selection_changed(&self.question_focus);
        cx.notify();
    }

    fn text_length_utf16(&mut self, window: &mut Window, _cx: &mut Context<Self>) -> Option<usize> {
        if !self.question_focus.is_focused(window) {
            return None;
        }
        Some(self.question_custom_text().encode_utf16().count())
    }
}

impl Render for Screen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::from_appearance(window.appearance());
        if matches!(self.main_view, MainView::Context) {
            let title = header::session_title(&self.model);
            let (status_label, status_variant) = header::status_badge(&self.model);
            let model =
                self.model.messages.iter().rev().find_map(|message| {
                    message.step.as_ref().map(|step| step.model.model.as_str())
                });
            let message_count = self.model.visible_messages().count();
            let tool_count = self
                .model
                .visible_messages()
                .flat_map(|message| message.parts.iter())
                .filter(|part| matches!(part, MessagePart::Tool(_)))
                .count();
            let view = crate::session::view::context::ContextView {
                title: &title,
                status_label: &status_label,
                status_variant,
                model,
                input_tokens: self.model.usage.input_tokens,
                output_tokens: self.model.usage.output_tokens,
                message_count,
                tool_count,
            };
            return crate::session::view::context::render(&theme, &view);
        }
        self.selection.begin_frame();
        // 松手事件可能丢在窗口之外；拖动状态已经结束时解除列表高度冻结。
        if self.list_state.is_scrollbar_dragging() && !self.answer_scrollbar.is_dragging() {
            self.list_state.scrollbar_drag_ended();
        }

        let now_ms = crate::time::now_millis();
        let viewport_height = window.viewport_size().height.as_f32();
        let revision = self.model.revision();
        if self.projected_revision != Some(revision) {
            let previous = self.projected.clone();
            let projected = {
                let previous_snapshot = previous.as_ref().map(|item| &item.snapshot);
                self::timeline::project_answer(
                    &self.model,
                    previous_snapshot,
                    &mut self.message_cache,
                )
            };
            let index = AnswerIndex::new(&projected.snapshot);
            let view = AnswerView {
                snapshot: &projected.snapshot,
                index: &index,
                fold_overrides: self.fold_overrides.as_ref(),
                open_groups: self.open_groups.as_ref(),
                open_rows: self.open_rows.as_ref(),
                now_ms,
                viewport_height,
                scrolls: &self.answer_scrolls,
                docs: self.docs.as_ref(),
            };
            let patch = self.rows.borrow_mut().update(
                &view,
                previous.as_ref().map(|item| &item.snapshot),
                false,
            );
            self.projected = Some(Rc::new(projected));
            self.projected_index = Some(Rc::new(index));
            self.projected_revision = Some(revision);
            self.apply_row_patch(patch);
        }
        let projected = self.projected.as_ref().expect("projected answer timeline");
        let index = self
            .projected_index
            .as_ref()
            .expect("projected answer index");
        let rows = self.rows.clone();
        let total_rows = self.rows.borrow().total();
        let timeline_entity = cx.weak_entity();
        let handler: Rc<dyn Fn(AnswerAction, &mut Window, &mut App)> =
            Rc::new(move |action, _window, cx| {
                let _ = timeline_entity.update(cx, |this, cx| {
                    this.handle_answer_action(action);
                    cx.notify();
                });
            });
        let snapshot_rc = projected.clone();
        let index_rc = index.clone();
        let docs_rc = self.docs.clone();
        let fold_overrides = self.fold_overrides.clone();
        let open_groups = self.open_groups.clone();
        let open_rows = self.open_rows.clone();
        let scrolls = self.answer_scrolls.clone();
        let selection = self.selection.clone();
        let row_theme = theme.clone();
        let timeline_content = gpui::list(self.list_state.clone(), move |position, _, _| {
            let Some(row) = rows.borrow().row_at(position) else {
                return div().into_any_element();
            };
            let answer_view = AnswerView {
                snapshot: &snapshot_rc.snapshot,
                index: &index_rc,
                fold_overrides: fold_overrides.as_ref(),
                open_groups: open_groups.as_ref(),
                open_rows: open_rows.as_ref(),
                now_ms,
                viewport_height,
                scrolls: scrolls.as_ref(),
                docs: docs_rc.as_ref(),
            };
            let entry = answer_view.render_row(&row_theme, &selection, row, handler.clone());
            div()
                .w_full()
                .flex()
                .justify_center()
                .child(
                    div()
                        .w_full()
                        .max_w(row_theme.layout.session_max_width)
                        .px(px(16.))
                        .when(position == 0, |el| el.pt(px(16.)))
                        .when(position + 1 == total_rows, |el| el.pb(px(40.)))
                        .child(entry),
                )
                .into_any_element()
        })
        .flex_1()
        .min_h(px(0.))
        .w_full()
        .into_any_element();

        let question_custom_state = self.question_input_state();
        let dock_view = requests::project(&self.dock);
        let dock_entity = cx.weak_entity();
        let question_input = QuestionInput {
            state: &question_custom_state,
            focus: &self.question_focus,
            entity: cx.entity(),
        };
        let dock = dock_view.map(|view| {
            crate::session::view::requests::render(
                &theme,
                &view,
                move |action, window, cx| {
                    let _ = dock_entity.update(cx, |this, cx| {
                        this.handle_dock_action(action, window, cx);
                    });
                },
                Some(question_input),
            )
        });
        let queue_rows: Vec<QueueRowView<'_>> = self
            .queue
            .iter()
            .map(|row| QueueRowView {
                id: row.id.as_str(),
                kind: row.kind_label(),
                text: row.text(),
                delivery: row.delivery_label(),
                toggle_label: queue::toggle_delivery(row).map(|delivery| match delivery {
                    QueueDelivery::Steer => "改为引导",
                    QueueDelivery::Kinbox => "改为等待",
                }),
            })
            .collect();
        let queue_entity = cx.weak_entity();
        let queue = crate::session::view::queue::render(
            &theme,
            &queue_rows,
            move |action, _window, cx| {
                let _ = queue_entity.update(cx, |this, cx| {
                    this.handle_queue_action(action);
                    cx.notify();
                });
            },
        );

        let selection_screen = cx.weak_entity();
        let selection_layer =
            widgets::selection_layer(self.selection.clone(), move |event, window, cx| {
                let _ = selection_screen.update(cx, |screen, cx| {
                    if event == SelectionEvent::Focus {
                        window.focus(&screen.focus_handle, cx);
                    }
                    cx.notify();
                });
            })
            .into_any_element();
        let following = self.list_state.is_following_tail();
        let bar_list = self.list_state.clone();
        let bar_entity = cx.weak_entity();
        let scrollbar = widgets::scroll_bar(
            &theme,
            gpui::SharedString::from("session-answer-scrollbar"),
            self.answer_scrollbar.clone(),
            move || answer_scroll_metrics(&bar_list),
            move |event, _window, cx| {
                let _ = bar_entity.update(cx, |screen, cx| {
                    screen.scroll_answers(event);
                    cx.notify();
                });
            },
        )
        .into_any_element();
        let screen_entity = cx.weak_entity();
        crate::session::view::screen::render(
            &theme,
            &crate::session::view::screen::ScreenView { following },
            timeline_content,
            selection_layer,
            queue,
            dock,
            scrollbar,
            move |_: &ClickEvent, _window, cx| {
                let _ = screen_entity.update(cx, |this, cx| {
                    this.list_state.set_follow_mode(FollowMode::Tail);
                    this.list_state.scroll_to_end();
                    cx.notify();
                });
            },
        )
        .track_focus(&self.focus_handle)
        .on_key_down(cx.listener(Self::on_key_down))
    }
}
