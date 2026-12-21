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
//! 视觉组件位于 [`ui::session`]；本模块只负责模型、状态机、投影与回调接线。

pub mod commands;
pub mod header;
pub mod model;
pub mod requests;
pub mod timeline;

use std::collections::HashSet;

use gpui::{
    ClickEvent, Context, Entity, Render, ScrollHandle, Window, prelude::*,
};
use protocol::event::Event;
use protocol::id::PermissionId;
use protocol::permission::PermissionReply;
use protocol::session::SessionSnapshot;
use ui::selection::SelectionHandle;
use ui::session::requests::{DockAction, PermissionReplyView};
use ui::session::timeline::TimelineAction;
use ui::theme::Theme;

use crate::navigation::{Navigation, Route};

use self::commands::{CommandAction, CommandContext, CommandId};
use self::model::SessionModel;
use self::requests::{
    AutoApproveEvent, AutoApproveEffect, FormReply, PermissionDecision, RequestDock,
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
    /// 问题、网页搜索或 MCP 征询答复，对应 `form.reply` / `websearch.providers`。
    Form(FormReply),
    /// 需要 runtime 执行的会话命令（导出、分叉、回退、重试等）。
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
    expanded_tools: HashSet<String>,
    pinned: bool,
    auto_approve: bool,
    outgoing: Vec<Outgoing>,
    auto_run: u64,
    last_scroll_top: f32,
    last_max_scroll: f32,
}

impl Screen {
    /// 创建会话屏幕；初始为空会话，后续由 `push_event` 或 `load_snapshot` 填充。
    pub fn new(cx: &mut gpui::Context<Self>, navigation: gpui::Entity<crate::navigation::Navigation>) -> Self {
        let _ = cx;
        Self {
            navigation,
            model: SessionModel::new(),
            dock: RequestDock::new(),
            follow: timeline::create_follow_state(),
            scroll: ScrollHandle::new(),
            selection: SelectionHandle::new(),
            expanded_tools: HashSet::new(),
            pinned: false,
            auto_approve: false,
            outgoing: Vec::new(),
            auto_run: 0,
            last_scroll_top: 0.,
            last_max_scroll: 0.,
        }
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
                for effect in self.dock.on_permission_resolved(request_id) {
                    self.outgoing.push(Outgoing::AutoApprove {
                        request_id: request_id.clone(),
                        effect,
                    });
                }
            }
            _ => {}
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
        self.expanded_tools.clear();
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
            .map(|effect| self.auto_outgoing(request_id, effect))
            .collect()
    }

    fn push_auto_effects(&mut self, effects: Vec<(PermissionId, AutoApproveEffect)>) {
        for (request_id, effect) in effects {
            let outgoing = self.auto_outgoing(&request_id, effect);
            self.outgoing.push(outgoing);
        }
    }

    fn auto_outgoing(&self, request_id: &PermissionId, effect: AutoApproveEffect) -> Outgoing {
        match effect {
            AutoApproveEffect::Reply { session_id, .. } => {
                Outgoing::Permission(PermissionDecision {
                    session_id,
                    request_id: request_id.clone(),
                    reply: PermissionReply::Once,
                })
            }
            other => Outgoing::AutoApprove {
                request_id: request_id.clone(),
                effect: other,
            },
        }
    }

    #[allow(dead_code)]
    fn handle_command(&mut self, id: CommandId, cx: &mut Context<Self>) {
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
                self.expanded_tools.clear();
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
                self.outgoing.push(Outgoing::Command(id));
            }
            _ => {
                self.outgoing.push(Outgoing::Command(id));
            }
        }
    }

    fn sync_scroll_follow(&mut self) {
        let top = (-f32::from(self.scroll.offset().y)).max(0.);
        let max = f32::from(self.scroll.max_offset().y).max(0.);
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
            DockAction::QuestionSubmit => {
                if let Some(reply) = self.dock.submit_question() {
                    self.outgoing.push(Outgoing::Form(reply));
                    cx.notify();
                }
            }
            DockAction::WebSearchSelect(value) => {
                self.dock.select_websearch(value);
                cx.notify();
            }
            DockAction::WebSearchSubmit { disable } => {
                if let Some(reply) = self.dock.submit_websearch(disable) {
                    self.outgoing.push(Outgoing::Form(reply));
                    cx.notify();
                }
            }
        }
    }
}

impl Render for Screen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::from_appearance(window.appearance());
        self.sync_scroll_follow();

        // 工作步骤按值返回，先落到局部变量供时间线视图借用。
        let working_step = self.model.working_step();
        let timeline_view = timeline::project(
            &self.model,
            &self.expanded_tools,
            working_step.as_ref(),
        );
        let timeline_entity = cx.weak_entity();
        let timeline_content = ui::session::timeline::render(
            &theme,
            &timeline_view,
            &self.selection,
            move |action, _window, cx| match action {
                TimelineAction::ToggleTool(tool_id) => {
                    let _ = timeline_entity.update(cx, |this, cx| {
                        if !this.expanded_tools.remove(tool_id.as_str()) {
                            this.expanded_tools.insert(tool_id);
                        }
                        cx.notify();
                    });
                }
            },
        );

        let dock_view = requests::project(&self.dock);
        let dock_entity = cx.weak_entity();
        let dock = dock_view.map(|view| {
            ui::session::requests::render(&theme, &view, move |action, _window, cx| {
                let _ = dock_entity.update(cx, |this, cx| {
                    this.handle_dock_action(action, cx);
                });
            })
        });

        let following = timeline::is_following(&self.follow);
        let screen_entity = cx.weak_entity();
        ui::session::screen::render(
            &theme,
            &ui::session::screen::ScreenView {
                scroll: &self.scroll,
                following,
            },
            timeline_content,
            dock,
            move |_: &ClickEvent, _window, cx| {
                let _ = screen_entity.update(cx, |this, cx| {
                    this.follow =
                        timeline::transition_follow(&this.follow, &FollowEvent::Follow);
                    this.scroll.scroll_to_bottom();
                    cx.notify();
                });
            },
        )
    }
}
