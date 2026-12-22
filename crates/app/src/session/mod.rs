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
pub mod requests;
pub mod timeline;
pub(crate) mod view;

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use gpui::{
    ClickEvent, ClipboardItem, Context, Entity, FocusHandle, IntoElement, KeyDownEvent, Render,
    ScrollHandle, Window, prelude::*,
};
use protocol::event::Event;
use protocol::id::PermissionId;
use protocol::permission::PermissionReply;
use protocol::session::SessionSnapshot;
use theme::Theme;
use ui::widgets::{self, SelectionEvent, SelectionHandle};

use crate::navigation::{Navigation, Route};
use crate::session::view::requests::{DockAction, PermissionReplyView};
use crate::shell::layout::MainView;

use self::answer::{AnswerAction, AnswerView};
use self::commands::{CommandAction, CommandContext, CommandId};
use self::model::{MessagePart, SessionModel};
use self::requests::{
    AutoApproveEffect, AutoApproveEvent, FormReply, PermissionDecision, RequestDock,
};
use self::timeline::{FollowEvent, FollowState};

/// 需要交给 runtime、导航或剪贴板层处理的输出。
///
/// 本模块只维护会话状态与界面；所有网络请求（权限答复、表单答复）和
/// 壳层动作都通过 [`Screen::drain_outgoing`] 交给接线方消费。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outgoing {
    /// 权限答复，对应 `permission.reply`。
    Permission(PermissionDecision),
    /// 自动审批的非回复效果：安排或取消重试定时器；回复本身会转为 [`Outgoing::Permission`]。
    AutoApprove {
        request_id: PermissionId,
        effect: AutoApproveEffect,
    },
    /// 问题、网页搜索或 MCP 征询答复；协议尚无 `form.reply`，当前不会产生。
    Form(FormReply),
    /// 需要 runtime 执行的会话命令；未接入后端的命令已在可用性层禁用。
    Command(CommandId),
    /// 需要壳层执行的文本复制。
    CopyText(String),
}

/// 会话屏幕实体，挂载在 `root.rs` 的路由分支中。
pub struct Screen {
    navigation: Entity<Navigation>,
    model: SessionModel,
    dock: RequestDock,
    follow: FollowState,
    scroll: ScrollHandle,
    selection: SelectionHandle,
    focus_handle: FocusHandle,
    /// 缓存的时间线投影结果，模型未变化时跨帧复用。
    projected: Option<timeline::ProjectedTimeline>,
    /// 投影结果对应的模型修订号。
    projected_revision: Option<u64>,
    fold_overrides: HashMap<String, bool>,
    open_groups: HashMap<String, bool>,
    open_rows: HashSet<String>,
    /// 回答页内部固定滚动框的句柄，按稳定键跨帧复用滚动位置。
    answer_scrolls: RefCell<HashMap<String, ScrollHandle>>,
    pinned: bool,
    auto_approve: bool,
    outgoing: Vec<Outgoing>,
    auto_run: u64,
    last_scroll_top: f32,
    last_max_scroll: f32,
    main_view: MainView,
}

impl Screen {
    /// 创建会话屏幕；初始为空会话，后续由 `push_event` 或 `load_snapshot` 填充。
    pub fn new(
        cx: &mut gpui::Context<Self>,
        navigation: gpui::Entity<crate::navigation::Navigation>,
    ) -> Self {
        let _ = cx;
        Self {
            navigation,
            model: SessionModel::new(),
            dock: RequestDock::new(),
            follow: timeline::create_follow_state(),
            scroll: ScrollHandle::new(),
            selection: SelectionHandle::new(),
            focus_handle: cx.focus_handle(),
            projected: None,
            projected_revision: None,
            fold_overrides: HashMap::new(),
            open_groups: HashMap::new(),
            open_rows: HashSet::new(),
            answer_scrolls: RefCell::new(HashMap::new()),
            pinned: false,
            auto_approve: false,
            outgoing: Vec::new(),
            auto_run: 0,
            last_scroll_top: 0.,
            last_max_scroll: 0.,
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
        if timeline::is_following(&self.follow) {
            self.scroll.scroll_to_bottom();
        }
    }

    /// 载入会话快照（历史消息与元信息）；会重置本地时间线视图。
    pub fn load_snapshot(&mut self, snapshot: &SessionSnapshot) {
        self.model = SessionModel::from_snapshot(snapshot);
        let auto_approve = self.auto_approve;
        self.dock = RequestDock::new();
        self.dock.set_auto_approve(auto_approve);
        self.reset_answer_state();
        self.outgoing.clear();
        self.follow = timeline::create_follow_state();
        self.last_scroll_top = 0.;
        self.last_max_scroll = 0.;
        self.scroll.scroll_to_bottom();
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
                self.follow = timeline::create_follow_state();
                self.scroll.scroll_to_bottom();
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

    fn sync_scroll_follow(&mut self) {
        let max = f32::from(self.scroll.max_offset().y).max(0.);
        // 滚动监听可能把 offset 推过底部边界，先收拢到合法范围再比较，
        // 否则下一帧回落会被误判成用户向上滚动而脱离跟随。
        let top = (-f32::from(self.scroll.offset().y)).max(0.).min(max);
        let moved_up = top < self.last_scroll_top - timeline::END_EPSILON;
        let shrank = max < self.last_max_scroll - timeline::END_EPSILON;
        if moved_up && !shrank {
            self.follow = timeline::transition_follow(
                &self.follow,
                &FollowEvent::ScrollIntent {
                    upward: true,
                    overflow: max > timeline::MIN_OVERFLOW,
                },
            );
        }
        if (top - self.last_scroll_top).abs() > f32::EPSILON
            || (max - self.last_max_scroll).abs() > f32::EPSILON
        {
            self.follow = timeline::transition_follow(
                &self.follow,
                &FollowEvent::Scroll {
                    scroll_top: top,
                    previous_top: self.last_scroll_top,
                    max_scroll: max,
                    previous_max_scroll: self.last_max_scroll,
                },
            );
            self.last_scroll_top = top;
            self.last_max_scroll = max;
        }
        if timeline::is_following(&self.follow) {
            self.scroll.scroll_to_bottom();
        }
    }

    /// 清空回答页的折叠与展开状态，并丢弃缓存的投影结果。
    fn reset_answer_state(&mut self) {
        self.projected = None;
        self.projected_revision = None;
        self.fold_overrides.clear();
        self.open_groups.clear();
        self.open_rows.clear();
        self.answer_scrolls.get_mut().clear();
    }

    /// 处理回答页上抛的动作。
    fn handle_answer_action(&mut self, action: AnswerAction) {
        match action {
            AnswerAction::ToggleFold(key) => {
                let folded = self.fold_overrides.get(&key).copied().unwrap_or(true);
                self.fold_overrides.insert(key, !folded);
            }
            AnswerAction::ToggleGroup { key, open } => {
                self.open_groups.insert(key, open);
            }
            AnswerAction::ToggleRow(key) => {
                if !self.open_rows.remove(&key) {
                    self.open_rows.insert(key);
                }
            }
            AnswerAction::Copy(text) => self.outgoing.push(Outgoing::CopyText(text)),
            // 分叉会话尚无后端协议，不产生会落入根视图报错分支的命令输出。
            AnswerAction::Fork(_) => {}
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
                if let Some(text) = self.selection.selected_text() {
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
    fn handle_dock_action(&mut self, action: DockAction, cx: &mut Context<Self>) {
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
            DockAction::QuestionTab(delta) => {
                self.dock.shift_question_tab(delta);
                cx.notify();
            }
            // 协议尚无 `form.reply`，停靠卡片只读展示并禁用提交按钮；这里不再
            // 产生无人消费的 `Outgoing::Form`。
            DockAction::QuestionSubmit => {}
            DockAction::WebSearchSelect(value) => {
                self.dock.select_websearch(value);
                cx.notify();
            }
            DockAction::WebSearchSubmit { .. } => {}
        }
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
        self.sync_scroll_follow();
        self.selection.begin_frame();

        let revision = self.model.revision();
        if self.projected_revision != Some(revision) {
            let projected = {
                let previous = self.projected.as_ref().map(|item| &item.snapshot);
                self::timeline::project_answer(&self.model, previous)
            };
            self.projected = Some(projected);
            self.projected_revision = Some(revision);
        }
        let projected = self.projected.as_ref().expect("projected answer timeline");
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|elapsed| elapsed.as_millis() as i64)
            .unwrap_or(0);
        let answer_view = AnswerView {
            snapshot: &projected.snapshot,
            fold_overrides: &self.fold_overrides,
            open_groups: &self.open_groups,
            open_rows: &self.open_rows,
            now_ms,
            viewport_height: window.viewport_size().height.as_f32(),
            scrolls: &self.answer_scrolls,
        };
        let timeline_entity = cx.weak_entity();
        let timeline_content = answer_view
            .render(&theme, &self.selection, move |action, _window, cx| {
                let _ = timeline_entity.update(cx, |this, cx| {
                    this.handle_answer_action(action);
                    cx.notify();
                });
            })
            .into_any_element();

        let dock_view = requests::project(&self.dock);
        let dock_entity = cx.weak_entity();
        let dock = dock_view.map(|view| {
            crate::session::view::requests::render(&theme, &view, move |action, _window, cx| {
                let _ = dock_entity.update(cx, |this, cx| {
                    this.handle_dock_action(action, cx);
                });
            })
        });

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
        let following = timeline::is_following(&self.follow);
        let screen_entity = cx.weak_entity();
        crate::session::view::screen::render(
            &theme,
            &crate::session::view::screen::ScreenView {
                scroll: &self.scroll,
                following,
            },
            timeline_content,
            selection_layer,
            dock,
            move |_: &ClickEvent, _window, cx| {
                let _ = screen_entity.update(cx, |this, cx| {
                    this.follow = timeline::transition_follow(&this.follow, &FollowEvent::Follow);
                    this.scroll.scroll_to_bottom();
                    cx.notify();
                });
            },
        )
        .track_focus(&self.focus_handle)
        .on_key_down(cx.listener(Self::on_key_down))
    }
}
