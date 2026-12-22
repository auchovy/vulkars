// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 消息输入区：多行编辑器、附件条、补全下拉与提交工具栏。
//!
//! 对应 Electron `packages/app/src/composer/` 与
//! `packages/app/src/session/composer/`。对外只通过 [`Screen`] 暴露输入区
//! 视图，纯模型与触发解析函数一并重导出，供主 agent 接线和单测使用。

mod attachments;
mod editor;
mod ime;
mod model;
mod suggestions;
pub(crate) mod view;

pub use model::{
    Attachment, AttachmentKind, Attachments, Controls, Draft, History, ModelOption,
    SubmissionState, UploadState,
};
pub use suggestions::{
    PopoverKind, Suggestion, SuggestionKind, SuggestionList, Trigger, default_commands,
    detect_trigger, history_suggestions,
};

use std::ops::Range;

use gpui::{
    App, Bounds, ClickEvent, Context, Div, Entity, FocusHandle, IntoElement, KeyDownEvent,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Render, Stateful,
    Subscription, Window, prelude::*,
};

use protocol::agent::AgentInfo;
use protocol::model::{ModelInfo, ModelRef};
use crate::composer::view::control::ModelLabel;
use crate::composer::view::editor::EditorGeometry;
use theme::Theme;

use crate::navigation::Navigation;

use self::editor::EditorAction;

/// 输入区屏幕实体。主 agent 在会话路由中创建并渲染它。
pub struct Screen {
    _navigation: Entity<Navigation>,
    _navigation_sub: Subscription,
    focus_handle: FocusHandle,
    pub draft: Draft,
    pub history: History,
    pub attachments: Attachments,
    pub submission: SubmissionState,
    pub controls: Controls,
    pub suggestions: SuggestionList,
    pub commands: Vec<Suggestion>,
    pub context_items: Vec<Suggestion>,
    shell_mode: bool,
    submitted: Vec<String>,
    /// 输入法组合文本的 UTF-16 范围；无组合时为 `None`。
    marked_range: Option<Range<usize>>,
    /// 文本输入区域在窗口中的 bounds，供 `character_index_for_point` 计算。
    editor_bounds: Option<Bounds<Pixels>>,
    /// 最近一次绘制的文本几何，供鼠标定位与拖选命中字符。
    editor_geometry: EditorGeometry,
    /// 鼠标左键是否正在拖选文本。
    selecting: bool,
    model_picker_open: bool,
    model_picker_active: Option<usize>,
    models_loaded: bool,
    model_request: Option<ModelRef>,
    /// 与 `controls.agents` 平行的后端代理 ID。
    agent_ids: Vec<String>,
    agent_request: Option<String>,
}

impl Screen {
    pub fn new(cx: &mut Context<Self>, navigation: Entity<Navigation>) -> Self {
        let subscription = cx.observe(&navigation, |_, _, cx| cx.notify());
        Self {
            _navigation: navigation,
            _navigation_sub: subscription,
            focus_handle: cx.focus_handle(),
            draft: Draft::default(),
            history: History::default(),
            attachments: Attachments::default(),
            submission: SubmissionState::Idle,
            controls: Controls::default(),
            suggestions: SuggestionList::default(),
            commands: default_commands(),
            context_items: Vec::new(),
            shell_mode: false,
            submitted: Vec::new(),
            marked_range: None,
            editor_bounds: None,
            editor_geometry: EditorGeometry::new(),
            selecting: false,
            model_picker_open: false,
            model_picker_active: None,
            models_loaded: false,
            model_request: None,
            agent_ids: Vec::new(),
            agent_request: None,
        }
    }

    /// 取走用户已提交、尚未发送到后端的提示词文本。
    pub fn take_submitted(&mut self) -> Vec<String> {
        std::mem::take(&mut self.submitted)
    }

    /// 用服务端模型目录替换候选，并选中默认模型或保留已有选择。
    pub fn set_models(
        &mut self,
        models: Vec<ModelInfo>,
        default: Option<ModelInfo>,
        cx: &mut Context<Self>,
    ) {
        let models = models.into_iter().map(ModelOption::from).collect();
        let default = default.map(ModelOption::from);
        self.controls.set_models(models, default);
        self.models_loaded = true;
        self.model_picker_active = self.selected_model_index();
        cx.notify();
    }

    /// 把已确认生效的模型同步到控件显示。
    pub fn apply_model(&mut self, model: &ModelRef, cx: &mut Context<Self>) {
        let selected = self
            .controls
            .models
            .iter()
            .find(|candidate| candidate.matches(model.provider.as_str(), &model.model))
            .cloned();
        if let Some(model) = selected {
            self.controls.select_model(model);
            self.model_picker_active = self.selected_model_index();
            cx.notify();
        }
    }

    fn selected_model_index(&self) -> Option<usize> {
        self.controls.model.as_ref().and_then(|selected| {
            self.controls
                .models
                .iter()
                .position(|model| model.matches(&selected.provider_id, &selected.id))
        })
    }

    /// 取走用户选择、等待主视图转发的模型切换请求。
    pub fn take_model_request(&mut self) -> Option<ModelRef> {
        self.model_request.take()
    }

    /// 当前选中的模型引用，用于新建会话时携带。
    pub fn selected_model(&self) -> Option<ModelRef> {
        self.controls.model.as_ref().map(ModelOption::model_ref)
    }

    /// 用服务端代理列表替换智能体候选，并保留与 ID 平行的映射。
    pub fn set_agents(&mut self, agents: Vec<AgentInfo>, cx: &mut Context<Self>) {
        let agents: Vec<AgentInfo> = agents.into_iter().filter(|agent| !agent.hidden).collect();
        if agents.is_empty() {
            return;
        }
        let names: Vec<String> = agents
            .iter()
            .map(|agent| {
                if agent.name.trim().is_empty() {
                    agent.id.clone()
                } else {
                    agent.name.clone()
                }
            })
            .collect();
        self.agent_ids = agents.into_iter().map(|agent| agent.id).collect();
        self.controls.set_agents(names);
        cx.notify();
    }

    /// 取走用户切换智能体、等待主视图转发的代理 ID。
    pub fn take_agent_request(&mut self) -> Option<String> {
        self.agent_request.take()
    }

    fn current_agent_id(&self) -> Option<String> {
        let index = self.controls.agent_index()?;
        self.agent_ids.get(index).cloned()
    }

    /// 替换文件/会话提及候选；补全下拉打开时立即重新过滤。
    pub fn set_context_items(&mut self, items: Vec<Suggestion>, cx: &mut Context<Self>) {
        self.context_items = items;
        self.refresh_open_mentions();
        cx.notify();
    }

    /// 替换斜杠命令候选；补全下拉打开时立即重新过滤。
    pub fn set_commands(&mut self, commands: Vec<Suggestion>, cx: &mut Context<Self>) {
        self.commands = commands;
        self.refresh_open_commands();
        cx.notify();
    }

    /// 打开历史搜索补全列表。
    pub fn open_history(&mut self, query: &str, cx: &mut Context<Self>) {
        if self.history.is_empty() {
            return;
        }
        self.suggestions.open_history(query, self.history.entries());
        cx.notify();
    }

    /// 服务端接受提交后调用：提交中转入流式输出。
    pub fn accept_submission(&mut self, cx: &mut Context<Self>) {
        self.submission = self.submission.on_accepted();
        cx.notify();
    }

    /// 本轮输出结束后调用：排队的下一条接续提交，否则回到空闲。
    pub fn finish_stream(&mut self, cx: &mut Context<Self>) {
        self.submission = self.submission.on_stream_finished();
        cx.notify();
    }

    /// 中止输出或取消排队。
    pub fn stop(&mut self, cx: &mut Context<Self>) {
        self.submission = self.submission.on_stop();
        cx.notify();
    }

    /// 回到新会话初始态：清空草稿、附件与提交状态。
    pub fn reset(&mut self, cx: &mut Context<Self>) {
        self.draft.clear();
        self.marked_range = None;
        self.selecting = false;
        self.attachments.clear();
        self.suggestions.close();
        self.model_picker_open = false;
        self.model_picker_active = None;
        self.model_request = None;
        self.agent_request = None;
        self.shell_mode = false;
        self.submission = SubmissionState::Idle;
        self.submitted.clear();
        cx.notify();
    }

    /// 把焦点移到编辑器。
    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    /// 当前是否处于 `!` 进入的 shell 模式。
    pub fn is_shell_mode(&self) -> bool {
        self.shell_mode
    }

    fn placeholder(&self) -> &str {
        if self.shell_mode {
            "输入 shell 命令…"
        } else if self.submission == SubmissionState::Idle {
            "随便问点什么， / 可查看命令， @ 可添加上下文…"
        } else {
            "添加后续消息，输入 / 使用命令，输入 @ 添加上下文..."
        }
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.submission == SubmissionState::Submitting {
            return;
        }
        let text = self.draft.text().to_string();
        if text.trim().is_empty() && self.attachments.is_empty() {
            return;
        }
        self.submitted.push(text.clone());
        self.history.record(&text);
        self.draft.clear();
        self.marked_range = None;
        self.selecting = false;
        self.attachments.clear();
        self.suggestions.close();
        self.model_picker_open = false;
        self.shell_mode = false;
        self.submission = self.submission.on_submit();
        window.notify_text_input_changed(&self.focus_handle);
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        let modifiers = event.keystroke.modifiers;
        let popover_visible = self.suggestions.is_open() && !self.suggestions.items().is_empty();

        if self.model_picker_open {
            match key {
                "up" => {
                    self.move_model_active(-1);
                    cx.stop_propagation();
                    cx.notify();
                    return;
                }
                "down" => {
                    self.move_model_active(1);
                    cx.stop_propagation();
                    cx.notify();
                    return;
                }
                "enter" | "return" if !modifiers.shift => {
                    self.confirm_model_active(cx);
                    cx.stop_propagation();
                    return;
                }
                "escape" => {
                    self.model_picker_open = false;
                    cx.stop_propagation();
                    cx.notify();
                    return;
                }
                _ => {
                    self.model_picker_open = false;
                    cx.notify();
                }
            }
        }

        if popover_visible {
            match key {
                "up" => {
                    self.suggestions.move_active(-1);
                    cx.stop_propagation();
                    cx.notify();
                    return;
                }
                "down" => {
                    self.suggestions.move_active(1);
                    cx.stop_propagation();
                    cx.notify();
                    return;
                }
                "tab" => {
                    self.confirm_suggestion(cx);
                    cx.stop_propagation();
                    return;
                }
                "enter" | "return" if !modifiers.shift => {
                    self.confirm_suggestion(cx);
                    cx.stop_propagation();
                    return;
                }
                "escape" => {
                    self.suggestions.close();
                    cx.stop_propagation();
                    cx.notify();
                    return;
                }
                _ => {}
            }
        }

        // 补全列表为空时不占位显示，也不能吞掉历史搜索快捷键。
        if key == "up" && modifiers.shift && !popover_visible {
            if !self.history.is_empty() {
                self.open_history("", cx);
                cx.stop_propagation();
            }
            return;
        }

        match editor::handle_key(&mut self.draft, event) {
            EditorAction::Edited => {
                self.marked_range = None;
                self.sync_suggestions();
                window.notify_text_input_changed(&self.focus_handle);
                window.notify_text_selection_changed(&self.focus_handle);
                cx.stop_propagation();
                cx.notify();
            }
            EditorAction::Submit => {
                cx.stop_propagation();
                self.submit(window, cx);
            }
            EditorAction::HistoryPrevious => {
                self.history_previous(cx);
                self.notify_text_changed(window);
                cx.stop_propagation();
            }
            EditorAction::HistoryNext => {
                self.history_next(cx);
                self.notify_text_changed(window);
                cx.stop_propagation();
            }
            EditorAction::AcceptSuggestion => {
                if popover_visible {
                    self.confirm_suggestion(cx);
                    self.notify_text_changed(window);
                    cx.stop_propagation();
                }
            }
            EditorAction::Dismiss => {
                if self.suggestions.is_open() {
                    self.suggestions.close();
                    cx.stop_propagation();
                    cx.notify();
                } else if self.shell_mode && self.draft.is_empty() {
                    self.shell_mode = false;
                    cx.stop_propagation();
                    cx.notify();
                }
            }
            EditorAction::Unhandled => {}
        }
    }

    fn notify_text_changed(&self, window: &mut Window) {
        window.notify_text_input_changed(&self.focus_handle);
        window.notify_text_selection_changed(&self.focus_handle);
    }

    fn begin_selection(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus_handle, cx);
        let Some(index) = self
            .editor_geometry
            .char_index_at(self.draft.text(), event.position)
        else {
            self.selecting = false;
            cx.notify();
            return;
        };
        match event.click_count {
            1 if event.modifiers.shift => {
                let anchor = self.draft.selection_anchor();
                self.draft.set_selection(anchor, index);
            }
            1 => self.draft.set_cursor(index),
            2 => {
                let range = self.draft.word_range_at(index);
                self.draft.set_selection(range.start, range.end);
            }
            _ => {
                let range = self.draft.line_range_at(index);
                self.draft.set_selection(range.start, range.end);
            }
        }
        self.selecting = true;
        self.marked_range = None;
        self.notify_text_changed(window);
        cx.notify();
    }

    fn drag_selection(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.selecting {
            return;
        }
        if !event.dragging() {
            self.selecting = false;
            return;
        }
        let Some(index) = self
            .editor_geometry
            .char_index_at(self.draft.text(), event.position)
        else {
            return;
        };
        if self.draft.cursor() == index {
            return;
        }
        let anchor = self.draft.selection_anchor();
        self.draft.set_selection(anchor, index);
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn end_selection(&mut self, event: &MouseUpEvent) {
        if event.button == MouseButton::Left {
            self.selecting = false;
        }
    }

    fn history_previous(&mut self, cx: &mut Context<Self>) {
        let current = self.draft.text().to_string();
        if let Some(entry) = self.history.previous(&current) {
            self.draft.set_text(entry);
            self.marked_range = None;
            self.suggestions.close();
            cx.notify();
        }
    }

    fn history_next(&mut self, cx: &mut Context<Self>) {
        if let Some(entry) = self.history.next() {
            self.draft.set_text(entry);
            self.marked_range = None;
            self.suggestions.close();
            cx.notify();
        }
    }

    fn sync_suggestions(&mut self) {
        if !self.shell_mode && self.draft.text() == "!" {
            self.draft.clear();
            self.shell_mode = true;
            self.suggestions.close();
            return;
        }
        if self.shell_mode {
            self.suggestions.close();
            return;
        }
        let cursor = self.draft.cursor();
        let before: String = self.draft.text().chars().take(cursor).collect();
        let mention_open = self.suggestions.kind() == Some(PopoverKind::Mention);
        match detect_trigger(&before, mention_open) {
            Some(Trigger::Command { query }) => {
                if self.suggestions.kind() == Some(PopoverKind::Command) {
                    self.suggestions.set_query(&query);
                    return;
                }
                self.suggestions.open_commands(&query, &self.commands);
            }
            Some(Trigger::Mention { query, .. }) => {
                if self.suggestions.kind() == Some(PopoverKind::Mention) {
                    self.suggestions.set_query(&query);
                    return;
                }
                self.suggestions.open_mentions(&query, &self.context_items);
            }
            None => self.suggestions.close(),
        }
    }

    fn refresh_open_mentions(&mut self) {
        if self.suggestions.kind() != Some(PopoverKind::Mention) {
            return;
        }
        let query = self.suggestions.query().to_string();
        self.suggestions.open_mentions(&query, &self.context_items);
    }

    fn refresh_open_commands(&mut self) {
        if self.suggestions.kind() != Some(PopoverKind::Command) {
            return;
        }
        let query = self.suggestions.query().to_string();
        self.suggestions.open_commands(&query, &self.commands);
    }

    fn toggle_model_picker(&mut self) {
        self.model_picker_open = !self.model_picker_open;
        if self.model_picker_open {
            self.suggestions.close();
            self.model_picker_active = self
                .selected_model_index()
                .or_else(|| (!self.controls.models.is_empty()).then_some(0));
        }
    }

    fn request_model(&mut self, model: ModelOption, cx: &mut Context<Self>) {
        self.model_picker_open = false;
        if self
            .controls
            .model
            .as_ref()
            .is_some_and(|current| current.matches(&model.provider_id, &model.id))
        {
            cx.notify();
            return;
        }
        self.model_request = Some(model.model_ref());
        cx.notify();
    }

    fn move_model_active(&mut self, delta: isize) {
        let len = self.controls.models.len();
        if len == 0 {
            self.model_picker_active = None;
            return;
        }
        self.model_picker_active = Some(match self.model_picker_active {
            Some(index) => (index as isize + delta).rem_euclid(len as isize) as usize,
            None if delta < 0 => len - 1,
            None => 0,
        });
    }

    fn confirm_model_active(&mut self, cx: &mut Context<Self>) {
        if let Some(model) = self
            .model_picker_active
            .and_then(|index| self.controls.models.get(index))
            .cloned()
        {
            self.request_model(model, cx);
        }
    }

    fn confirm_suggestion(&mut self, cx: &mut Context<Self>) {
        if let Some(item) = self.suggestions.take_active() {
            self.accept_suggestion(&item);
            cx.notify();
        }
    }

    fn pick_suggestion(&mut self, id: &str) {
        let picked = self
            .suggestions
            .items()
            .iter()
            .find(|item| item.id == id)
            .cloned();
        if let Some(item) = picked {
            self.suggestions.close();
            self.marked_range = None;
            self.accept_suggestion(&item);
        }
    }

    fn accept_suggestion(&mut self, item: &Suggestion) {
        self.marked_range = None;
        match item.kind {
            SuggestionKind::Command => {
                let text = format!("{} ", item.label);
                self.draft.replace_range(0, self.draft.char_count(), &text);
            }
            SuggestionKind::History => {
                self.draft.set_text(item.label.clone());
            }
            SuggestionKind::File | SuggestionKind::Session => {
                let cursor = self.draft.cursor();
                let before: String = self.draft.text().chars().take(cursor).collect();
                let start = match detect_trigger(&before, true) {
                    Some(Trigger::Mention { start, .. }) => start,
                    _ => cursor,
                };
                let text = format!("@{} ", item.label);
                self.draft.replace_range(start, cursor, &text);
            }
        }
        self.suggestions.close();
    }

    fn render_editor(
        &self,
        theme: &Theme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let focused = self.focus_handle.is_focused(window);
        editor::render(
            theme,
            &self.draft,
            self.placeholder(),
            focused,
            &self.focus_handle,
            &self.editor_geometry,
            cx.entity(),
        )
        .track_focus(&self.focus_handle)
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, event: &MouseDownEvent, window, cx| {
                this.begin_selection(event, window, cx);
            }),
        )
        .on_key_down(
            cx.listener(|this: &mut Screen, event: &KeyDownEvent, window, cx| {
                this.on_key_down(event, window, cx);
            }),
        )
    }

    fn render_toolbar(&self, theme: &Theme, cx: &mut Context<Self>) -> Div {
        let weak = cx.weak_entity();
        let on_agent = move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
            let _ = weak.update(cx, |this, cx| {
                if this.controls.agents.is_empty() {
                    return;
                }
                this.controls.cycle_agent();
                this.agent_request = this.current_agent_id();
                cx.notify();
            });
        };
        let weak = cx.weak_entity();
        let on_model = move |event: &MouseDownEvent, window: &mut Window, cx: &mut App| {
            if event.button != MouseButton::Left {
                return;
            }
            cx.stop_propagation();
            let _ = weak.update(cx, |this, cx| {
                this.toggle_model_picker();
                window.focus(&this.focus_handle, cx);
                cx.notify();
            });
        };
        let weak = cx.weak_entity();
        let on_attach = move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
            let _ = weak.update(cx, |this, cx| {
                window.focus(&this.focus_handle, cx);
                cx.notify();
            });
        };
        let submit = self.submit_button(theme, cx);

        let attach = crate::composer::view::control::attach_button(theme, on_attach);
        let agent = crate::composer::view::control::agent_button(theme, &self.controls.agent, on_agent);
        let model = crate::composer::view::control::model_wrapper(crate::composer::view::control::model_button(
            theme,
            self.controls.model.as_ref().map(|model| ModelLabel {
                provider_id: &model.provider_id,
                name: model.display_name(),
            }),
            self.model_picker_open,
            on_model,
        ));

        crate::composer::view::control::toolbar(theme, attach, agent, model, submit)
    }

    fn render_model_picker(&self, theme: &Theme, cx: &mut Context<Self>) -> Stateful<Div> {
        let rows: Vec<Stateful<Div>> =
            self.controls
                .models
                .iter()
                .enumerate()
                .map(|(index, option)| {
                    let model = option.clone();
                    let weak = cx.weak_entity();
                    let on_click = move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                        let _ = weak.update(cx, |this, cx| {
                            this.request_model(model.clone(), cx);
                        });
                    };
                    let selected =
                        self.controls.model.as_ref().is_some_and(|current| {
                            current.matches(&option.provider_id, &option.id)
                        });
                    let active = self.model_picker_active == Some(index);
                    crate::composer::view::control::model_row(
                        theme,
                        format!("composer-model-{}-{}", option.provider_id, option.id).into(),
                        option.display_name(),
                        &option.provider_id,
                        selected,
                        active,
                        on_click,
                    )
                })
                .collect();
        let weak = cx.weak_entity();
        let on_out = move |_: &MouseDownEvent, _: &mut Window, cx: &mut App| {
            let _ = weak.update(cx, |this, cx| {
                if this.model_picker_open {
                    this.model_picker_open = false;
                    cx.notify();
                }
            });
        };
        let empty_label = if self.models_loaded {
            "暂无可用模型"
        } else {
            "正在加载模型…"
        };
        let count = self.controls.models.len();

        crate::composer::view::control::model_picker(theme, rows, count, empty_label, on_out)
    }

    fn submit_button(&self, theme: &Theme, cx: &mut Context<Self>) -> Stateful<Div> {
        let stopping = self.submission.can_stop();
        let submitting = self.submission == SubmissionState::Submitting;
        let has_content = !self.draft.text().trim().is_empty() || !self.attachments.is_empty();
        let enabled = stopping || (!submitting && has_content);
        let weak = cx.weak_entity();
        let on_click = move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
            let _ = weak.update(cx, |this, cx| {
                if this.submission.can_stop() {
                    this.stop(cx);
                } else {
                    this.submit(window, cx);
                }
            });
        };

        crate::composer::view::control::submit_button(theme, stopping, enabled, on_click)
    }
}

impl Render for Screen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::from_appearance(window.appearance());
        let popover = if self.model_picker_open {
            Some(self.render_model_picker(&theme, cx))
        } else {
            let this = cx.weak_entity();
            let on_pick = move |id: &str, _: &ClickEvent, window: &mut Window, cx: &mut App| {
                let _ = this.update(cx, |this, cx| {
                    this.pick_suggestion(id);
                    this.notify_text_changed(window);
                    cx.notify();
                });
            };
            suggestions::render(&theme, &self.suggestions, on_pick)
        };
        let attachment_strip = if self.attachments.is_empty() {
            None
        } else {
            let this = cx.weak_entity();
            let on_remove = move |id: u64, _: &ClickEvent, _: &mut Window, cx: &mut App| {
                let _ = this.update(cx, |this, cx| {
                    this.attachments.remove(id);
                    cx.notify();
                });
            };
            Some(attachments::render(
                &theme,
                self.attachments.items(),
                on_remove,
            ))
        };
        let editor = self.render_editor(&theme, window, cx);
        let toolbar = self.render_toolbar(&theme, cx);

        crate::composer::view::control::screen(&theme, popover, attachment_strip, editor, toolbar)
    }
}
