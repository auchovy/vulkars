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
    Attachment, AttachmentKind, AttachmentSource, Attachments, ComposerStatusView,
    ContextStatusView, Controls, Draft, History, MAX_INLINE_BYTES, ModelOption, PromptFile,
    Quote, Quotes, StatusPromptChars, SubmissionState, SubmittedPrompt, UploadState,
    context_status_view, inline_mime_for_name,
};
pub use suggestions::{
    PopoverKind, Suggestion, SuggestionKind, SuggestionList, Trigger, default_commands,
    detect_trigger, history_suggestions,
};

use std::cell::RefCell;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui::{
    Action, AnyElement, App, Bounds, ClickEvent, ClipboardEntry, ClipboardItem, Context, Div,
    Entity, EntityInputHandler, ExternalPaths, FocusHandle, IntoElement, KeyDownEvent, MouseButton,
    MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, PathPromptOptions, Pixels, Render, ScrollHandle, SharedString,
    Stateful, Subscription, Window, div, point, prelude::*, px,
};

use ai::provider_rank;
use protocol::agent::AgentInfo;
use protocol::model::{ModelInfo, ModelRef, ProviderInfo};
use theme::Theme;
use ui::widgets::{SliderDrag, SliderEvent, utf16_to_char_range};

use crate::composer::view::control::ModelLabel;
use crate::composer::view::status::StatusPanel;
use crate::composer::view::editor::EditorGeometry;
use crate::composer::view::model_card::{
    CurrentModelView, ModelCardContent, ModelCardHandlers, ModelGroupView, ModelListView,
    ModelMainView, ModelRowView, VariantView,
};
use crate::navigation::Navigation;
use crate::providers::models::matches_model_search;

use self::editor::EditorAction;

/// 模型卡片当前显示的页：推理强度主页与模型列表页。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ModelPickerPage {
    Main,
    Models,
}

/// 模型列表一次过滤、分组与排序后的快照。
struct ModelListSnapshot {
    groups: Vec<ModelGroupSnapshot>,
    entries: Vec<ModelEntrySnapshot>,
}

impl ModelListSnapshot {
    fn selected_index(
        &self,
        models: &[ModelOption],
        selected: Option<&ModelOption>,
    ) -> Option<usize> {
        let selected = selected?;
        self.entries.iter().position(|entry| {
            models
                .get(entry.option_index)
                .is_some_and(|option| option.matches(&selected.provider_id, &selected.id))
        })
    }
}

struct ModelGroupSnapshot {
    provider_name: String,
    /// 指向 `ModelListSnapshot::entries` 的索引，保持显示顺序。
    entry_indices: Vec<usize>,
}

struct ModelEntrySnapshot {
    /// `Controls::models` 中的下标。
    option_index: usize,
    /// 滚动列表直接子元素中的显示项下标（组头也占一项）。
    display_index: usize,
}

/// 把选中的回答文本引用到输入区。
#[derive(Clone, Debug, PartialEq, Eq, Action)]
#[action(namespace = composer, no_json)]
pub struct QuoteSelection {
    pub text: SharedString,
}

/// 输入区屏幕实体。主 agent 在会话路由中创建并渲染它。
pub struct Screen {
    _navigation: Entity<Navigation>,
    _navigation_sub: Subscription,
    focus_handle: FocusHandle,
    pub draft: Draft,
    pub history: History,
    pub attachments: Attachments,
    pub quotes: Quotes,
    pub submission: SubmissionState,
    pub controls: Controls,
    pub suggestions: SuggestionList,
    /// 补全列表的滚动位置，高亮移动时滚动到可见项。
    suggestion_scroll: ScrollHandle,
    /// 每次打开补全浮层递增，给弹出动画提供独立且稳定的元素 ID。
    suggestion_serial: usize,
    /// 打开历史补全前的草稿快照，关闭历史列表时恢复。
    history_restore: Option<String>,
    pub commands: Vec<Suggestion>,
    pub context_items: Vec<Suggestion>,
    /// 输入卡片下方状态行的数据快照。
    status_view: ComposerStatusView,
    /// 当前展开的状态明细弹层。
    status_panel: Option<StatusPanel>,
    /// 状态按钮在窗口中的命中区域，用于判断点击外部时是否落在状态按钮上。
    status_hit_areas: Rc<RefCell<crate::composer::view::status::StatusHitAreas>>,
    shell_mode: bool,
    submitted: Vec<SubmittedPrompt>,
    /// 输入法组合文本的 UTF-16 范围；无组合时为 `None`。
    marked_range: Option<Range<usize>>,
    /// 文本输入区域在窗口中的 bounds，供 `character_index_for_point` 计算。
    editor_bounds: Option<Bounds<Pixels>>,
    /// 最近一次绘制的文本几何，供鼠标定位与拖选命中字符。
    editor_geometry: EditorGeometry,
    /// 鼠标左键是否正在拖选文本。
    selecting: bool,
    model_picker_open: bool,
    model_picker_page: ModelPickerPage,
    /// 模型列表页当前高亮的可见模型下标（过滤、分组后的扁平顺序）。
    model_picker_active: Option<usize>,
    /// 每次打开递增，给弹出动画提供独立且稳定的元素 ID。
    model_picker_serial: usize,
    model_search_focus: FocusHandle,
    model_search_query: String,
    /// 模型搜索框里输入法组合文本的 UTF-16 范围；无组合时为 `None`。
    model_search_marked_range: Option<Range<usize>>,
    model_scroll: ScrollHandle,
    model_variant_drag: Option<SliderDrag>,
    providers: Vec<ProviderInfo>,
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
            quotes: Quotes::default(),
            submission: SubmissionState::Idle,
            controls: Controls::default(),
            suggestions: SuggestionList::default(),
            suggestion_scroll: ScrollHandle::default(),
            suggestion_serial: 0,
            history_restore: None,
            commands: default_commands(),
            context_items: Vec::new(),
            status_view: ComposerStatusView::default(),
            status_panel: None,
            status_hit_areas: Rc::new(RefCell::new(Default::default())),
            shell_mode: false,
            submitted: Vec::new(),
            marked_range: None,
            editor_bounds: None,
            editor_geometry: EditorGeometry::new(),
            selecting: false,
            model_picker_open: false,
            model_picker_page: ModelPickerPage::Main,
            model_picker_active: None,
            model_picker_serial: 0,
            model_search_focus: cx.focus_handle(),
            model_search_query: String::new(),
            model_search_marked_range: None,
            model_scroll: ScrollHandle::default(),
            model_variant_drag: None,
            providers: Vec::new(),
            models_loaded: false,
            model_request: None,
            agent_ids: Vec::new(),
            agent_request: None,
        }
    }

    /// 取走用户已提交、尚未发送到后端的提示词。
    pub fn take_submitted(&mut self) -> Vec<SubmittedPrompt> {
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
        if self.model_picker_open
            && self.model_picker_page == ModelPickerPage::Main
            && !self.has_model_variants()
        {
            self.model_picker_page = ModelPickerPage::Models;
            self.model_search_query.clear();
            self.model_search_marked_range = None;
            self.model_variant_drag = None;
            self.scroll_model_list_top();
        }
        self.sync_model_active_to_selection();
        cx.notify();
    }

    /// 用服务端供应商目录替换显示名称来源。
    pub fn set_providers(&mut self, providers: Vec<ProviderInfo>, cx: &mut Context<Self>) {
        self.providers = providers;
        self.sync_model_active_to_selection();
        cx.notify();
    }

    /// 把已确认生效的模型同步到控件显示，并从引用恢复变体。
    pub fn apply_model(&mut self, model: &ModelRef, cx: &mut Context<Self>) {
        let selected = self
            .controls
            .models
            .iter()
            .find(|candidate| candidate.matches(model.provider.as_str(), &model.model))
            .cloned();
        if let Some(mut selected) = selected {
            let variant = model.variant.as_deref().unwrap_or("default");
            // 引用里带了候选列表没有的变体时回退到默认档位，保持显示与生效模型一致。
            if !selected.set_variant(variant) {
                selected.variant = "default".to_owned();
            }
            self.controls.select_model(selected);
            self.sync_model_active_to_selection();
            cx.notify();
        }
    }

    /// 供应商显示名；目录尚未加载或名称为空时回退到供应商标识。
    fn provider_name<'a>(&'a self, provider_id: &'a str) -> &'a str {
        self.providers
            .iter()
            .find(|provider| provider.id.as_str() == provider_id)
            .map(|provider| provider.name.as_str())
            .filter(|name| !name.is_empty())
            .unwrap_or(provider_id)
    }

    /// 当前模型是否声明了默认档位之外的推理强度变体。
    fn has_model_variants(&self) -> bool {
        self.controls
            .model
            .as_ref()
            .is_some_and(ModelOption::has_variants)
    }

    /// 卡片当前是否展示模型列表页：页面切到列表，或当前模型没有可选变体。
    fn shows_model_list(&self) -> bool {
        self.model_picker_page == ModelPickerPage::Models || !self.has_model_variants()
    }

    /// 让模型列表页的高亮项跟随当前选中模型；没有可见模型时清除高亮。
    fn sync_model_active_to_selection(&mut self) {
        if !self.model_picker_open || !self.shows_model_list() {
            self.model_picker_active = None;
            return;
        }
        let snapshot = self.model_list_snapshot();
        self.model_picker_active = snapshot
            .selected_index(&self.controls.models, self.controls.model.as_ref())
            .or_else(|| (!snapshot.entries.is_empty()).then_some(0));
    }

    /// 取走用户选择、等待主视图转发的模型切换请求。
    pub fn take_model_request(&mut self) -> Option<ModelRef> {
        self.model_request.take()
    }

    /// 当前选中的模型引用，用于新建会话时携带。
    pub fn selected_model(&self) -> Option<ModelRef> {
        self.controls.model.as_ref().map(ModelOption::model_ref)
    }

    /// 指定模型的上下文与输出上限；测量模型未记录时回退到当前选中模型，
    /// 已记录的模型必须仍在目录中且未废弃。
    pub fn model_limits(&self, provider_id: &str, model_id: &str) -> Option<(u64, u64)> {
        let option = if provider_id.is_empty() || model_id.is_empty() {
            self.controls.model.as_ref()
        } else {
            self.controls
                .models
                .iter()
                .find(|option| option.matches(provider_id, model_id))
        }?;
        (!option.deprecated).then_some((option.context_limit, option.output_limit))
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

    /// 更新输入区底部状态行；数据来自当前会话模型与模型限制。
    pub fn set_status(&mut self, status: ComposerStatusView, cx: &mut Context<Self>) {
        if self.status_view == status {
            return;
        }
        self.status_view = status;
        if let Some(panel) = self.status_panel {
            if !crate::composer::view::status::panel_available(&self.status_view, panel) {
                self.status_panel = None;
            }
        }
        cx.notify();
    }

    /// 打开历史搜索补全列表；关闭时恢复打开前的草稿。
    pub fn open_history(&mut self, query: &str, cx: &mut Context<Self>) {
        if self.history.is_empty() {
            return;
        }
        if self.suggestions.kind() != Some(PopoverKind::History) {
            self.history_restore = Some(self.draft.text().to_string());
            self.suggestion_serial = self.suggestion_serial.wrapping_add(1);
        }
        self.suggestions.open_history(query, self.history.entries());
        self.scroll_suggestions_top();
        cx.notify();
    }

    /// 关闭补全下拉；`restore_history` 为真且正在浏览历史时恢复打开前的草稿。
    fn close_suggestions(&mut self, restore_history: bool) {
        if restore_history && self.suggestions.kind() == Some(PopoverKind::History) {
            if let Some(text) = self.history_restore.take() {
                if self.draft.text() != text {
                    self.draft.set_text(text);
                    self.marked_range = None;
                }
            }
        }
        self.history_restore = None;
        self.suggestions.close();
        self.scroll_suggestions_top();
    }

    fn scroll_suggestions_top(&self) {
        self.suggestion_scroll.set_offset(point(px(0.), px(0.)));
    }

    fn reveal_active_suggestion(&self) {
        if let Some(index) = self.suggestions.active_index() {
            self.suggestion_scroll.scroll_to_item(index);
        }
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
        self.quotes.clear();
        self.close_suggestions(false);
        self.status_panel = None;
        self.status_view = ComposerStatusView::default();
        self.reset_model_picker();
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

    /// 输入区是否持有键盘焦点（编辑器或模型搜索框）。
    pub fn is_focused(&self, window: &Window) -> bool {
        self.focus_handle.is_focused(window) || self.model_search_focus.is_focused(window)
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
        let draft_text = self.draft.text().to_string();
        let quote = self.quotes.format();
        let text = match (draft_text.trim().is_empty(), quote.is_empty()) {
            (true, true) => String::new(),
            (true, false) => quote,
            (false, true) => draft_text.clone(),
            (false, false) => format!("{draft_text}\n{quote}"),
        };
        let files = self
            .attachments
            .items()
            .iter()
            .map(Attachment::prompt_file)
            .collect::<Vec<_>>();
        if text.trim().is_empty() && files.is_empty() {
            return;
        }
        self.submitted.push(SubmittedPrompt { text, files });
        self.history.record(&draft_text);
        self.draft.clear();
        self.marked_range = None;
        self.selecting = false;
        self.attachments.clear();
        self.quotes.clear();
        self.close_suggestions(false);
        self.reset_model_picker();
        self.shell_mode = false;
        self.submission = self.submission.on_submit();
        window.notify_text_input_changed(&self.focus_handle);
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    /// 把选中的回答文本加入引用列表。
    pub fn add_quote(&mut self, text: String, subject: Option<String>, cx: &mut Context<Self>) {
        if self.quotes.add(&text, subject.as_deref()).is_some() {
            self.marked_range = None;
            self.close_suggestions(false);
            cx.notify();
        }
    }

    /// 从剪贴板粘贴：图片与文件路径变成附件，纯文本写入草稿或模型搜索框。
    pub fn paste_clipboard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(item) = cx.read_from_clipboard() else {
            return;
        };
        self.apply_clipboard(&item, window, cx);
    }

    pub(super) fn apply_clipboard(
        &mut self,
        item: &ClipboardItem,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.model_search_focus.is_focused(window) {
            if let Some(text) = clipboard_text(item) {
                let text = text.replace("\r\n", "\n").replace(['\r', '\n'], " ");
                self.replace_text_in_range(None, &text, window, cx);
            }
            return;
        }
        let mut handled = false;
        for entry in &item.entries {
            if let ClipboardEntry::Image(image) = entry {
                let mime = image.format.mime_type();
                let extension = match mime {
                    "image/jpeg" => "jpg",
                    "image/gif" => "gif",
                    "image/webp" => "webp",
                    _ => "png",
                };
                let name = self.clipboard_image_name(extension);
                self.attachments.add(
                    &name,
                    image.bytes.len() as u64,
                    AttachmentSource::Inline {
                        mime: mime.to_owned(),
                        bytes: image.bytes.clone(),
                    },
                );
                handled = true;
            }
        }
        if !handled {
            for entry in &item.entries {
                if let ClipboardEntry::ExternalPaths(paths) = entry {
                    for path in paths.paths() {
                        self.add_file_path(path);
                    }
                    handled = true;
                }
            }
        }
        if handled {
            self.marked_range = None;
            self.selecting = false;
            cx.notify();
            return;
        }
        let Some(text) = clipboard_text(item) else {
            return;
        };
        let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
        self.selecting = false;
        self.replace_text_in_range(None, &normalized, window, cx);
    }

    fn clipboard_image_name(&self, extension: &str) -> String {
        let mut index = 1;
        loop {
            let name = if index == 1 {
                format!("clipboard.{extension}")
            } else {
                format!("clipboard-{index}.{extension}")
            };
            if !self.attachments.items().iter().any(|item| item.name == name) {
                return name;
            }
            index += 1;
        }
    }

    fn add_file_path(&mut self, path: &Path) -> bool {
        let Ok(metadata) = std::fs::metadata(path) else {
            return false;
        };
        if !metadata.is_file() {
            return false;
        }
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .filter(|name| !name.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| path.to_string_lossy().into_owned());
        let size = metadata.len();
        let source = match inline_mime_for_name(&name) {
            Some(mime) if size <= MAX_INLINE_BYTES => match std::fs::read(path) {
                Ok(bytes) => AttachmentSource::Inline {
                    mime: mime.to_owned(),
                    bytes,
                },
                Err(_) => AttachmentSource::Path {
                    path: path.to_string_lossy().into_owned(),
                },
            },
            _ => AttachmentSource::Path {
                path: path.to_string_lossy().into_owned(),
            },
        };
        let size = match &source {
            AttachmentSource::Inline { bytes, .. } => bytes.len() as u64,
            AttachmentSource::Path { .. } => size,
        };
        self.attachments.add(&name, size, source).is_some()
    }

    /// 把一组本地文件加入附件；拖拽与文件选择器共用。
    pub fn add_paths(&mut self, paths: &[PathBuf], window: &mut Window, cx: &mut Context<Self>) {
        let mut changed = false;
        for path in paths {
            changed |= self.add_file_path(path);
        }
        if changed {
            window.focus(&self.focus_handle, cx);
            cx.notify();
        }
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        let modifiers = event.keystroke.modifiers;
        if (modifiers.control || modifiers.platform) && !modifiers.alt && key == "v" {
            cx.stop_propagation();
            self.paste_clipboard(window, cx);
            return;
        }
        if self.status_panel.is_some() {
            if key == "escape" {
                self.status_panel = None;
                cx.stop_propagation();
                cx.notify();
                return;
            }
            self.status_panel = None;
            cx.notify();
        }
        if self.model_picker_open {
            if self.shows_model_list() {
                self.handle_model_search_key(event, window, cx);
                return;
            }
            match key {
                "left" | "down" => {
                    self.step_variant(-1, cx);
                    cx.stop_propagation();
                    return;
                }
                "right" | "up" => {
                    self.step_variant(1, cx);
                    cx.stop_propagation();
                    return;
                }
                "home" => {
                    self.select_variant_index(0, cx);
                    cx.stop_propagation();
                    return;
                }
                "end" => {
                    self.select_variant_index(usize::MAX, cx);
                    cx.stop_propagation();
                    return;
                }
                "enter" | "return" if !modifiers.shift => {
                    self.open_models_page(window, cx);
                    cx.stop_propagation();
                    return;
                }
                "escape" => {
                    self.close_model_picker(window, cx);
                    cx.stop_propagation();
                    return;
                }
                _ => {
                    // 其他按键关闭卡片后继续按编辑器语义处理该键。
                    self.reset_model_picker();
                    cx.notify();
                }
            }
        }

        if self.suggestions.is_open() && (modifiers.control || modifiers.platform) && key == "g" {
            self.close_suggestions(true);
            self.notify_text_changed(window);
            cx.stop_propagation();
            cx.notify();
            return;
        }

        if self.suggestions.is_open() {
            let control = modifiers.control
                && !modifiers.platform
                && !modifiers.alt
                && !modifiers.shift;
            let direction = if key == "up" || (control && key == "p") {
                Some(-1)
            } else if key == "down" || (control && key == "n") {
                Some(1)
            } else {
                None
            };
            if let Some(delta) = direction {
                // 空结果时不占用方向键，继续交给历史导航或编辑器。
                if !self.suggestions.items().is_empty() {
                    if self.suggestions.move_active(delta) {
                        self.reveal_active_suggestion();
                    }
                    cx.stop_propagation();
                    cx.notify();
                    return;
                }
            } else {
                match key {
                    "tab" => {
                        if self.suggestions.kind() == Some(PopoverKind::History) {
                            self.close_suggestions(true);
                            self.notify_text_changed(window);
                        } else {
                            self.confirm_suggestion(cx);
                            self.notify_text_changed(window);
                        }
                        cx.stop_propagation();
                        cx.notify();
                        return;
                    }
                    "enter" | "return" if !modifiers.shift => {
                        self.confirm_suggestion(cx);
                        self.notify_text_changed(window);
                        cx.stop_propagation();
                        cx.notify();
                        return;
                    }
                    "escape" => {
                        self.close_suggestions(true);
                        self.notify_text_changed(window);
                        cx.stop_propagation();
                        cx.notify();
                        return;
                    }
                    "backspace"
                        if self.suggestions.kind() == Some(PopoverKind::Command)
                            && self.suggestions.query().is_empty() =>
                    {
                        // 退出命令菜单但不改动草稿，避免一次退格同时关闭并删字。
                        self.close_suggestions(false);
                        cx.stop_propagation();
                        cx.notify();
                        return;
                    }
                    "pageup" | "pagedown" => {
                        cx.stop_propagation();
                        return;
                    }
                    _ => {}
                }
            }
        }
        if key == "up" && modifiers.shift {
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
                if self.suggestions.is_open() {
                    self.confirm_suggestion(cx);
                    self.notify_text_changed(window);
                    cx.stop_propagation();
                }
            }
            EditorAction::Dismiss => {
                if self.suggestions.is_open() {
                    self.close_suggestions(true);
                    self.notify_text_changed(window);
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
        if self.history.is_navigating() {
            // 浏览历史时只有回到文本首端，上键才继续翻更早的一条。
            if self.draft.cursor() != 0 {
                return;
            }
        } else if !self.draft.is_empty() {
            // 非空草稿保留给光标编辑，空输入时才用上键进入历史。
            return;
        }
        let current = self.draft.text().to_string();
        if let Some(entry) = self.history.previous(&current) {
            self.draft.set_text(entry);
            self.draft.set_cursor(0);
            self.marked_range = None;
            self.close_suggestions(false);
            cx.notify();
        }
    }

    fn history_next(&mut self, cx: &mut Context<Self>) {
        if self.draft.cursor() != self.draft.char_count() {
            return;
        }
        if let Some(entry) = self.history.next() {
            self.draft.set_text(entry);
            self.marked_range = None;
            self.close_suggestions(false);
            cx.notify();
        }
    }

    fn sync_suggestions(&mut self) {
        if !self.shell_mode && self.draft.text() == "!" {
            self.draft.clear();
            self.shell_mode = true;
            self.close_suggestions(false);
            return;
        }
        if self.shell_mode {
            self.close_suggestions(false);
            return;
        }
        let cursor = self.draft.cursor();
        let before: String = self.draft.text().chars().take(cursor).collect();
        let mention_open = self.suggestions.kind() == Some(PopoverKind::Mention);
        // 再次按下 `@`：查询为空时撤回触发符并关闭，否则保留正文直接关闭。
        if mention_open && self.suggestions.query().is_empty() && before.ends_with("@@") {
            let cursor = self.draft.cursor();
            self.draft.replace_range(cursor.saturating_sub(2), cursor, "");
            self.marked_range = None;
            self.close_suggestions(false);
            return;
        }
        match detect_trigger(&before, mention_open) {
            Some(Trigger::Command { query }) => {
                // 空输入按 `/` 打开后再按 `/`：撤回两个斜杠并关闭补全。
                if query == "/" && self.draft.text() == "//" {
                    self.draft.clear();
                    self.marked_range = None;
                    self.close_suggestions(false);
                    return;
                }
                if self.suggestions.kind() == Some(PopoverKind::Command) {
                    if self.suggestions.query() != query {
                        self.suggestions.set_query(&query);
                        self.scroll_suggestions_top();
                    }
                    return;
                }
                self.history_restore = None;
                self.suggestion_serial = self.suggestion_serial.wrapping_add(1);
                self.suggestions.open_commands(&query, &self.commands);
                self.scroll_suggestions_top();
            }
            Some(Trigger::Mention { query, .. }) => {
                if self.suggestions.kind() == Some(PopoverKind::Mention) {
                    if self.suggestions.query() != query {
                        self.suggestions.set_query(&query);
                        self.scroll_suggestions_top();
                    }
                } else {
                    self.history_restore = None;
                    self.suggestion_serial = self.suggestion_serial.wrapping_add(1);
                    self.suggestions.open_mentions(&query, &self.context_items);
                    self.scroll_suggestions_top();
                }
                // 带空格的查询没有匹配时结束提及，让 `@` 可以继续用作普通正文。
                if self.suggestions.query().chars().any(char::is_whitespace)
                    && self.suggestions.items().is_empty()
                {
                    self.suggestions.close();
                    self.scroll_suggestions_top();
                }
            }
            None => self.close_suggestions(false),
        }
    }

    fn refresh_open_mentions(&mut self) {
        if self.suggestions.kind() != Some(PopoverKind::Mention) {
            return;
        }
        self.suggestions.refresh_mentions(&self.context_items);
    }

    fn refresh_open_commands(&mut self) {
        if self.suggestions.kind() != Some(PopoverKind::Command) {
            return;
        }
        self.suggestions.refresh_commands(&self.commands);
    }

    /// 把模型卡片重置为关闭状态，并清掉临时搜索与拖动状态。
    fn reset_model_picker(&mut self) {
        self.model_picker_open = false;
        self.model_picker_page = ModelPickerPage::Main;
        self.model_picker_active = None;
        self.model_search_query.clear();
        self.model_search_marked_range = None;
        self.model_variant_drag = None;
    }

    fn toggle_model_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.model_picker_open {
            self.close_model_picker(window, cx);
            return;
        }
        self.close_suggestions(false);
        self.status_panel = None;
        self.model_picker_open = true;
        self.model_picker_page = ModelPickerPage::Main;
        self.model_picker_active = None;
        self.model_picker_serial = self.model_picker_serial.wrapping_add(1);
        self.model_search_query.clear();
        self.model_search_marked_range = None;
        self.model_variant_drag = None;
        if self.has_model_variants() {
            window.focus(&self.focus_handle, cx);
            cx.notify();
        } else {
            // 没有推理强度档位的模型没有主页可看，直接打开模型列表。
            self.open_models_page(window, cx);
        }
    }

    fn close_model_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.reset_model_picker();
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    fn open_models_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.model_picker_page = ModelPickerPage::Models;
        self.marked_range = None;
        self.model_search_query.clear();
        self.model_search_marked_range = None;
        self.model_variant_drag = None;
        self.sync_model_active_to_selection();
        self.scroll_model_list_top();
        window.focus(&self.model_search_focus, cx);
        cx.notify();
    }

    fn back_to_main(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.model_picker_page = ModelPickerPage::Main;
        self.model_picker_active = None;
        self.model_search_query.clear();
        self.model_search_marked_range = None;
        self.model_variant_drag = None;
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    /// 按搜索词过滤模型，再按流行度排序供应商、按名称排序组内模型。
    fn model_list_snapshot(&self) -> ModelListSnapshot {
        struct GroupBuilder {
            provider_id: String,
            provider_name: String,
            sort_key: String,
            option_indices: Vec<usize>,
        }

        let query = self.model_search_query.as_str();
        let mut builders: Vec<GroupBuilder> = Vec::new();
        for (option_index, option) in self.controls.models.iter().enumerate() {
            let provider_name = self.provider_name(&option.provider_id);
            let values = [option.display_name(), option.id.as_str(), provider_name];
            if !matches_model_search(query, &values) {
                continue;
            }
            if let Some(group) = builders
                .iter_mut()
                .find(|group| group.provider_id == option.provider_id)
            {
                group.option_indices.push(option_index);
            } else {
                builders.push(GroupBuilder {
                    provider_id: option.provider_id.clone(),
                    provider_name: provider_name.to_owned(),
                    sort_key: provider_name.to_lowercase(),
                    option_indices: vec![option_index],
                });
            }
        }
        builders.sort_by(|a, b| {
            provider_rank(&a.provider_id)
                .cmp(&provider_rank(&b.provider_id))
                .then_with(|| a.sort_key.cmp(&b.sort_key))
        });

        let mut entries = Vec::new();
        let mut groups = Vec::with_capacity(builders.len());
        let mut display_index = 0;
        for mut builder in builders {
            builder.option_indices.sort_by_cached_key(|&option_index| {
                self.controls.models[option_index]
                    .display_name()
                    .to_lowercase()
            });
            // 每个分组头在滚动容器里占一个直接子元素。
            display_index += 1;
            let mut entry_indices = Vec::with_capacity(builder.option_indices.len());
            for option_index in builder.option_indices {
                entry_indices.push(entries.len());
                entries.push(ModelEntrySnapshot {
                    option_index,
                    display_index,
                });
                display_index += 1;
            }
            groups.push(ModelGroupSnapshot {
                provider_name: builder.provider_name,
                entry_indices,
            });
        }
        ModelListSnapshot { groups, entries }
    }

    /// 过滤结果变化后把高亮重置为第一条可见模型。
    fn reset_model_active(&mut self) {
        let snapshot = self.model_list_snapshot();
        self.model_picker_active = (!snapshot.entries.is_empty()).then_some(0);
    }

    fn scroll_model_list_top(&self) {
        self.model_scroll.set_offset(point(px(0.), px(0.)));
    }

    fn handle_model_search_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.stop_propagation();
        let key = event.keystroke.key.as_str();
        let modifiers = event.keystroke.modifiers;
        match key {
            "escape" => {
                if !self.model_search_query.is_empty() {
                    self.clear_model_search(window, cx);
                } else if self.has_model_variants() {
                    self.back_to_main(window, cx);
                } else {
                    self.close_model_picker(window, cx);
                }
            }
            "up" => self.move_model_active(-1, cx),
            "down" => self.move_model_active(1, cx),
            "enter" | "return" if !modifiers.shift => {
                self.confirm_model_active(window, cx);
            }
            _ => {
                if modifiers.control || modifiers.alt || modifiers.platform {
                    return;
                }
                if crate::module::edit_query(&mut self.model_search_query, event) {
                    self.model_search_marked_range = None;
                    self.reset_model_active();
                    self.scroll_model_list_top();
                    window.notify_text_input_changed(&self.model_search_focus);
                    cx.notify();
                }
            }
        }
    }

    fn clear_model_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.model_search_query.clear();
        self.model_search_marked_range = None;
        self.reset_model_active();
        self.scroll_model_list_top();
        window.focus(&self.model_search_focus, cx);
        window.notify_text_input_changed(&self.model_search_focus);
        window.notify_text_selection_changed(&self.model_search_focus);
        cx.notify();
    }

    fn select_model_row(
        &mut self,
        option_index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(model) = self.controls.models.get(option_index).cloned() else {
            return;
        };
        self.request_model(model, window, cx);
    }

    fn request_model(&mut self, model: ModelOption, window: &mut Window, cx: &mut Context<Self>) {
        self.reset_model_picker();
        let unchanged = self.controls.model.as_ref().is_some_and(|current| {
            current.matches(&model.provider_id, &model.id) && current.variant == model.variant
        });
        if !unchanged {
            self.model_request = Some(model.model_ref());
        }
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    fn set_variant(&mut self, variant: &str, cx: &mut Context<Self>) {
        if !self.controls.set_model_variant(variant) {
            return;
        }
        self.model_request = self.controls.model.as_ref().map(ModelOption::model_ref);
        cx.notify();
    }

    /// 按方向键在变体档位间移动，边界处停住不循环。
    fn step_variant(&mut self, delta: isize, cx: &mut Context<Self>) {
        let Some(current) = self.controls.model.as_ref() else {
            return;
        };
        let last = current.variant_options().len() as isize - 1;
        let next = (current.variant_index() as isize + delta).clamp(0, last);
        self.select_variant_index(next as usize, cx);
    }

    fn select_variant_index(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(current) = self.controls.model.as_ref() else {
            return;
        };
        let options = current.variant_options();
        if options.is_empty() {
            return;
        }
        let index = index.min(options.len() - 1);
        let variant = options[index].to_owned();
        self.set_variant(&variant, cx);
    }

    fn handle_variant_event(&mut self, event: SliderEvent, cx: &mut Context<Self>) {
        match event {
            SliderEvent::Drag { drag, .. } => {
                self.model_variant_drag = Some(drag);
                cx.notify();
            }
            SliderEvent::Commit(index) => {
                self.model_variant_drag = None;
                self.select_variant_index(index, cx);
                cx.notify();
            }
            SliderEvent::Cancel => {
                self.model_variant_drag = None;
                cx.notify();
            }
        }
    }

    fn move_model_active(&mut self, delta: isize, cx: &mut Context<Self>) {
        let snapshot = self.model_list_snapshot();
        let len = snapshot.entries.len();
        if len == 0 {
            self.model_picker_active = None;
            cx.notify();
            return;
        }
        let next = match self.model_picker_active {
            Some(index) => (index as isize + delta).rem_euclid(len as isize) as usize,
            None if delta < 0 => len - 1,
            None => 0,
        };
        self.model_picker_active = Some(next);
        self.model_scroll
            .scroll_to_item(snapshot.entries[next].display_index);
        cx.notify();
    }

    fn confirm_model_active(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(active) = self.model_picker_active else {
            return;
        };
        let snapshot = self.model_list_snapshot();
        let Some(entry) = snapshot.entries.get(active) else {
            return;
        };
        let Some(model) = self.controls.models.get(entry.option_index).cloned() else {
            return;
        };
        self.request_model(model, window, cx);
    }

    fn confirm_suggestion(&mut self, cx: &mut Context<Self>) {
        if let Some(item) = self.suggestions.take_active() {
            self.history_restore = None;
            self.scroll_suggestions_top();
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
            self.close_suggestions(false);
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
        self.close_suggestions(false);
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
            self.marked_range.clone(),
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

    fn render_toolbar(&self, theme: &Theme, window: &Window, cx: &mut Context<Self>) -> Div {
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
                this.toggle_model_picker(window, cx);
            });
        };
        let weak = cx.weak_entity();
        let on_attach = move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
            let receiver = cx.prompt_for_paths(PathPromptOptions {
                files: true,
                directories: false,
                multiple: true,
                prompt: None,
            });
            let _ = weak.update(cx, |this, cx| {
                window.focus(&this.focus_handle, cx);
                cx.spawn_in(window, async move |this, cx| {
                    let Ok(Ok(Some(paths))) = receiver.await else {
                        return;
                    };
                    let _ = this.update_in(cx, |this, window, cx| {
                        this.add_paths(&paths, window, cx);
                    });
                })
                .detach();
            });
        };
        let submit = self.submit_button(theme, cx);

        let attach = crate::composer::view::control::attach_button(theme, on_attach);
        let agent =
            crate::composer::view::control::agent_button(theme, &self.controls.agent, on_agent);
        let panel = if self.model_picker_open {
            Some(self.render_model_card(theme, window, cx))
        } else {
            None
        };
        let model = crate::composer::view::control::model_wrapper(
            crate::composer::view::control::model_button(
                theme,
                self.controls.model.as_ref().map(|model| ModelLabel {
                    provider_name: self.provider_name(&model.provider_id),
                    name: model.display_name(),
                }),
                self.model_picker_open,
                on_model,
            ),
            panel,
        );

        crate::composer::view::control::toolbar(theme, attach, agent, model, submit)
    }

    fn render_model_card(
        &self,
        theme: &Theme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let content = if !self.shows_model_list() {
            let current = self.controls.model.as_ref();
            let provider = current
                .map(|model| self.provider_name(&model.provider_id))
                .filter(|name| !name.is_empty());
            ModelCardContent::Main(ModelMainView {
                current: CurrentModelView {
                    provider,
                    name: current.map(ModelOption::display_name).unwrap_or_default(),
                },
                variant: VariantView {
                    label: current
                        .map(|model| variant_label(&model.variant))
                        .unwrap_or_default(),
                    options: current
                        .map(|model| model.variant_options().len())
                        .unwrap_or(1)
                        .max(1),
                    selected: current.map(ModelOption::variant_index).unwrap_or_default(),
                    drag: self.model_variant_drag,
                },
            })
        } else {
            let snapshot = self.model_list_snapshot();
            let groups = snapshot
                .groups
                .iter()
                .map(|group| {
                    let rows = group
                        .entry_indices
                        .iter()
                        .map(|&entry_index| {
                            let entry = &snapshot.entries[entry_index];
                            let option = &self.controls.models[entry.option_index];
                            let selected = self.controls.model.as_ref().is_some_and(|current| {
                                current.matches(&option.provider_id, &option.id)
                            });
                            ModelRowView {
                                option_index: entry.option_index,
                                name: option.display_name(),
                                selected,
                                active: self.model_picker_active == Some(entry_index),
                            }
                        })
                        .collect();
                    ModelGroupView {
                        provider_name: group.provider_name.clone(),
                        rows,
                    }
                })
                .collect();
            let empty_label = if !self.model_search_query.trim().is_empty() {
                "未找到模型"
            } else if self.models_loaded {
                "暂无可用模型"
            } else {
                "正在加载模型…"
            };
            ModelCardContent::Models(ModelListView {
                has_variants: self.has_model_variants(),
                query: self.model_search_query.as_str(),
                marked: self
                    .model_search_marked_range
                    .clone()
                    .map(|range| utf16_to_char_range(&self.model_search_query, &range)),
                groups,
                empty_label,
            })
        };

        let handlers = ModelCardHandlers {
            on_variant: {
                let weak = cx.weak_entity();
                Rc::new(move |event, _window, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        this.handle_variant_event(event, cx);
                    });
                })
            },
            on_open_models: {
                let weak = cx.weak_entity();
                Rc::new(move |_event, window, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        this.open_models_page(window, cx);
                    });
                })
            },
            on_back: {
                let weak = cx.weak_entity();
                Rc::new(move |_event, window, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        this.back_to_main(window, cx);
                    });
                })
            },
            on_search_key: {
                let weak = cx.weak_entity();
                Rc::new(move |event, window, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        this.handle_model_search_key(event, window, cx);
                    });
                })
            },
            on_clear_search: {
                let weak = cx.weak_entity();
                Rc::new(move |_event, window, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        this.clear_model_search(window, cx);
                    });
                })
            },
            on_select: {
                let weak = cx.weak_entity();
                Rc::new(move |option_index, _event, window, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        this.select_model_row(option_index, window, cx);
                    });
                })
            },
            on_out: {
                let weak = cx.weak_entity();
                Rc::new(move |_event, window, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        if this.model_picker_open {
                            // 搜索框随卡片移除，不能让焦点停在已卸载的输入句柄上。
                            if this.model_search_focus.is_focused(window) {
                                window.blur(cx);
                            }
                            this.reset_model_picker();
                            cx.notify();
                        }
                    });
                })
            },
        };

        crate::composer::view::model_card::render(
            theme,
            window,
            content,
            self.model_picker_serial,
            &self.model_scroll,
            &self.model_search_focus,
            cx.entity(),
            handlers,
        )
    }

    fn submit_button(&self, theme: &Theme, cx: &mut Context<Self>) -> Stateful<Div> {
        let stopping = self.submission.can_stop();
        let submitting = self.submission == SubmissionState::Submitting;
        let has_content = !self.draft.text().trim().is_empty()
            || !self.attachments.is_empty()
            || !self.quotes.is_empty();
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
        let this = cx.weak_entity();
        let on_pick = move |id: &str, _: &ClickEvent, window: &mut Window, cx: &mut App| {
            let _ = this.update(cx, |this, cx| {
                this.pick_suggestion(id);
                this.notify_text_changed(window);
                cx.notify();
            });
        };
        let popover = suggestions::render(
            &theme,
            &self.suggestions,
            self.suggestion_serial,
            &self.suggestion_scroll,
            on_pick,
        );
        let accessories = if self.attachments.is_empty() && self.quotes.is_empty() {
            None
        } else {
            let mut strip = div().flex().flex_col().gap_2();
            if !self.quotes.is_empty() {
                let this = cx.weak_entity();
                let on_remove = move |id: u64, _: &ClickEvent, _: &mut Window, cx: &mut App| {
                    let _ = this.update(cx, |this, cx| {
                        this.quotes.remove(id);
                        cx.notify();
                    });
                };
                let views = self
                    .quotes
                    .items()
                    .iter()
                    .map(|quote| crate::composer::view::quotes::QuoteView {
                        id: quote.id,
                        preview: quote.preview(),
                    })
                    .collect::<Vec<_>>();
                strip = strip.child(crate::composer::view::quotes::render(
                    &theme, &views, on_remove,
                ));
            }
            if !self.attachments.is_empty() {
                let this = cx.weak_entity();
                let on_remove = move |id: u64, _: &ClickEvent, _: &mut Window, cx: &mut App| {
                    let _ = this.update(cx, |this, cx| {
                        this.attachments.remove(id);
                        cx.notify();
                    });
                };
                strip = strip.child(attachments::render(
                    &theme,
                    self.attachments.items(),
                    on_remove,
                ));
            }
            Some(strip.into_any_element())
        };
        let editor = self.render_editor(&theme, window, cx);
        let toolbar = self.render_toolbar(&theme, window, cx);
        let status_entity = cx.weak_entity();
        let on_status_toggle = move |panel: StatusPanel, _: &ClickEvent, _: &mut Window, cx: &mut App| {
            let _ = status_entity.update(cx, |this, cx| {
                this.close_suggestions(false);
                this.status_panel = if this.status_panel == Some(panel) {
                    None
                } else {
                    Some(panel)
                };
                cx.notify();
            });
        };
        let status_areas = self.status_hit_areas.clone();
        let dismiss_entity = cx.weak_entity();
        let on_status_dismiss =
            move |event: &MouseDownEvent, _: &mut Window, cx: &mut App| {
                // 点状态按钮由按钮自己切换，避免关闭后又在 click 里重新打开。
                if status_areas.borrow().contains(&event.position) {
                    return;
                }
                let _ = dismiss_entity.update(cx, |this, cx| {
                    if this.status_panel.take().is_some() {
                        cx.notify();
                    }
                });
            };
        let status = crate::composer::view::status::render(
            &theme,
            &self.status_view,
            self.status_panel,
            self.status_hit_areas.clone(),
            on_status_toggle,
            on_status_dismiss,
        );

        let drop_target = cx.weak_entity();
        crate::composer::view::control::screen(
            &theme, popover, accessories, editor, toolbar, status,
        )
            .can_drop(|dragged, _, _| dragged.downcast_ref::<ExternalPaths>().is_some())
            .on_drop::<ExternalPaths>(move |paths, window, cx| {
                let _ = drop_target.update(cx, |this, cx| {
                    this.add_paths(paths.paths(), window, cx);
                });
            })
    }
}

/// 从剪贴板条目提取纯文本。
fn clipboard_text(item: &ClipboardItem) -> Option<String> {
    let text = item
        .entries
        .iter()
        .filter_map(|entry| match entry {
            ClipboardEntry::String(string) => Some(string.text.as_str()),
            _ => None,
        })
        .collect::<String>();
    (!text.is_empty()).then_some(text)
}

/// 变体标签：取变体 ID 首字母大写，对应 CSS `capitalize`。
fn variant_label(variant: &str) -> String {
    let mut chars = variant.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}
