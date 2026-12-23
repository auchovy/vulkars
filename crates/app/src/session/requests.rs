// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 会话请求停靠与审批模型（对应 `packages/app/src/session/requests/**`）。
//!
//! 协议层暂时没有 `FormInfo`、`form.*` 事件与 `websearch.providers` 接口，
//! 问题、MCP 征询与网页搜索表单先由本模块的 [`FormInfo`] 承载；runtime 与
//! client 接入后由调用方把真实表单转成这里的模型，再按 [`FormReply`] 回写。

use std::collections::{BTreeMap, HashMap};

use crate::session::view::requests::{
    DockView, ElicitationDockView, ElicitationFieldView, PermissionDockView, QuestionDockView,
    QuestionFieldView, QuestionOptionView, WebSearchDockView, WebSearchOptionView,
};
use protocol::id::{PermissionId, SessionId};
use protocol::permission::{PermissionReply, PermissionRequest};

pub const AUTO_APPROVE_RETRY_LIMIT: u32 = 2;
pub const AUTO_APPROVE_RETRY_DELAY_MS: u64 = 1_000;
/// 协议层尚无 `form.reply` 时，停靠表单只读展示的原因说明。
pub const FORM_UNAVAILABLE: &str = "表单提交尚未接入后端（缺少 form.reply 命令），当前仅可查看。";

/// 单个权限请求的自动审批生命周期（对应 `auto-approve-machine.ts`）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AutoApproveState {
    Pending,
    Replying {
        session_id: SessionId,
        project_id: Option<String>,
        run_id: String,
        attempt: u32,
    },
    WaitingRetry {
        session_id: SessionId,
        project_id: Option<String>,
        run_id: String,
        attempt: u32,
    },
    Replied,
    GaveUp {
        project_id: Option<String>,
    },
}

/// 驱动自动审批状态机的事件。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AutoApproveEvent {
    Approve {
        session_id: SessionId,
        project_id: Option<String>,
        run_id: String,
    },
    ReplySucceeded {
        run_id: String,
        attempt: u32,
    },
    ReplyFailed {
        run_id: String,
        attempt: u32,
    },
    RetryDue {
        run_id: String,
        attempt: u32,
    },
    Cancel,
    Resolved,
}

/// 状态机交给外层驱动执行的动作。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AutoApproveEffect {
    Reply {
        session_id: SessionId,
        run_id: String,
        attempt: u32,
    },
    ScheduleRetry {
        run_id: String,
        attempt: u32,
        delay_ms: u64,
    },
    CancelRetry,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AutoApproveTransition {
    pub state: AutoApproveState,
    pub effects: Vec<AutoApproveEffect>,
}

pub fn initial_auto_approve_state() -> AutoApproveState {
    AutoApproveState::Pending
}

/// 纯状态迁移；不匹配当前阶段或轮次的事件原样返回。
pub fn transition_auto_approve(
    state: &AutoApproveState,
    event: &AutoApproveEvent,
) -> AutoApproveTransition {
    match event {
        AutoApproveEvent::Resolved => match state {
            AutoApproveState::Pending | AutoApproveState::Replied => unchanged(state),
            AutoApproveState::WaitingRetry { .. } => changed(
                AutoApproveState::Replied,
                vec![AutoApproveEffect::CancelRetry],
            ),
            AutoApproveState::Replying { .. } | AutoApproveState::GaveUp { .. } => {
                changed(AutoApproveState::Replied, Vec::new())
            }
        },
        AutoApproveEvent::Cancel => match state {
            AutoApproveState::Pending | AutoApproveState::Replied => unchanged(state),
            AutoApproveState::WaitingRetry { .. } => changed(
                AutoApproveState::Pending,
                vec![AutoApproveEffect::CancelRetry],
            ),
            AutoApproveState::Replying { .. } | AutoApproveState::GaveUp { .. } => {
                changed(AutoApproveState::Pending, Vec::new())
            }
        },
        AutoApproveEvent::Approve {
            session_id,
            project_id,
            run_id,
        } => {
            if !matches!(state, AutoApproveState::Pending) {
                return unchanged(state);
            }
            let next = AutoApproveState::Replying {
                session_id: session_id.clone(),
                project_id: project_id.clone(),
                run_id: run_id.clone(),
                attempt: 0,
            };
            changed(
                next,
                vec![AutoApproveEffect::Reply {
                    session_id: session_id.clone(),
                    run_id: run_id.clone(),
                    attempt: 0,
                }],
            )
        }
        AutoApproveEvent::ReplySucceeded { run_id, attempt } => match state {
            AutoApproveState::Replying {
                run_id: current_run,
                attempt: current_attempt,
                ..
            } if current_run == run_id && current_attempt == attempt => {
                changed(AutoApproveState::Replied, Vec::new())
            }
            _ => unchanged(state),
        },
        AutoApproveEvent::ReplyFailed { run_id, attempt } => match state {
            AutoApproveState::Replying {
                session_id,
                project_id,
                run_id: current_run,
                attempt: current_attempt,
            } if current_run == run_id && current_attempt == attempt => {
                if *current_attempt >= AUTO_APPROVE_RETRY_LIMIT {
                    return changed(
                        AutoApproveState::GaveUp {
                            project_id: project_id.clone(),
                        },
                        Vec::new(),
                    );
                }
                let next_attempt = current_attempt + 1;
                let next = AutoApproveState::WaitingRetry {
                    session_id: session_id.clone(),
                    project_id: project_id.clone(),
                    run_id: current_run.clone(),
                    attempt: next_attempt,
                };
                changed(
                    next,
                    vec![AutoApproveEffect::ScheduleRetry {
                        run_id: current_run.clone(),
                        attempt: next_attempt,
                        delay_ms: AUTO_APPROVE_RETRY_DELAY_MS * u64::from(next_attempt),
                    }],
                )
            }
            _ => unchanged(state),
        },
        AutoApproveEvent::RetryDue { run_id, attempt } => match state {
            AutoApproveState::WaitingRetry {
                session_id,
                project_id,
                run_id: current_run,
                attempt: current_attempt,
            } if current_run == run_id && current_attempt == attempt => {
                let next = AutoApproveState::Replying {
                    session_id: session_id.clone(),
                    project_id: project_id.clone(),
                    run_id: current_run.clone(),
                    attempt: *current_attempt,
                };
                changed(
                    next,
                    vec![AutoApproveEffect::Reply {
                        session_id: session_id.clone(),
                        run_id: current_run.clone(),
                        attempt: *current_attempt,
                    }],
                )
            }
            _ => unchanged(state),
        },
    }
}

/// 权限停靠是否还需要用户处理（对应 TS `needsUser`）。
pub fn needs_user(state: &AutoApproveState, auto_approve: bool) -> bool {
    match state {
        AutoApproveState::Replied => false,
        AutoApproveState::GaveUp { .. } => true,
        AutoApproveState::Pending
        | AutoApproveState::Replying { .. }
        | AutoApproveState::WaitingRetry { .. } => !auto_approve,
    }
}

fn changed(state: AutoApproveState, effects: Vec<AutoApproveEffect>) -> AutoApproveTransition {
    AutoApproveTransition { state, effects }
}

fn unchanged(state: &AutoApproveState) -> AutoApproveTransition {
    AutoApproveTransition {
        state: state.clone(),
        effects: Vec::new(),
    }
}

/// 表单类别；由协议补齐后可直接替换为协议枚举。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormKind {
    Question,
    WebSearchProvider,
    McpElicitation,
    Other,
}

impl FormKind {
    pub fn from_metadata(kind: Option<&str>) -> Self {
        match kind {
            Some("question") => Self::Question,
            Some("websearch.provider") => Self::WebSearchProvider,
            Some("mcp-elicitation") => Self::McpElicitation,
            _ => Self::Other,
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Question => "需要回答",
            Self::WebSearchProvider => "网页搜索",
            Self::McpElicitation => "需要确认",
            Self::Other => "请求",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FormOption {
    pub value: String,
    pub label: String,
}

impl FormOption {
    pub fn new(value: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FormField {
    String {
        key: String,
        label: String,
        options: Vec<FormOption>,
        required: bool,
    },
    Multiselect {
        key: String,
        label: String,
        options: Vec<FormOption>,
        required: bool,
    },
}

impl FormField {
    pub fn key(&self) -> &str {
        match self {
            Self::String { key, .. } | Self::Multiselect { key, .. } => key,
        }
    }

    pub fn label(&self) -> &str {
        match self {
            Self::String { label, .. } | Self::Multiselect { label, .. } => label,
        }
    }

    pub fn options(&self) -> &[FormOption] {
        match self {
            Self::String { options, .. } | Self::Multiselect { options, .. } => options,
        }
    }

    pub fn required(&self) -> bool {
        match self {
            Self::String { required, .. } | Self::Multiselect { required, .. } => *required,
        }
    }

    pub fn is_multi(&self) -> bool {
        matches!(self, Self::Multiselect { .. })
    }
}

/// 会话级表单（问题、网页搜索提供方、MCP 征询）的本地模型。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FormInfo {
    pub id: String,
    pub session_id: SessionId,
    pub kind: FormKind,
    pub title: String,
    pub description: Option<String>,
    pub fields: Vec<FormField>,
}

impl FormInfo {
    pub fn new(id: impl Into<String>, session_id: SessionId, kind: FormKind) -> Self {
        Self {
            id: id.into(),
            session_id,
            kind,
            title: kind.title().to_owned(),
            description: None,
            fields: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuestionFieldState {
    pub answers: Vec<String>,
    pub custom: String,
    pub custom_on: bool,
}

/// 问题表单的当前选择状态（对应 TS `question-state.ts` 的缓存结构）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuestionState {
    pub tab: usize,
    pub fields: Vec<QuestionFieldState>,
    pub form_id: Option<String>,
}

impl QuestionState {
    pub fn empty() -> Self {
        Self {
            tab: 0,
            fields: Vec::new(),
            form_id: None,
        }
    }

    pub fn for_form(form: &FormInfo) -> Self {
        Self {
            tab: 0,
            fields: form
                .fields
                .iter()
                .map(|_| QuestionFieldState {
                    answers: Vec::new(),
                    custom: String::new(),
                    custom_on: false,
                })
                .collect(),
            form_id: Some(form.id.clone()),
        }
    }

    pub fn sync(&mut self, form: &FormInfo) {
        if self.form_id.as_deref() != Some(form.id.as_str())
            || self.fields.len() != form.fields.len()
        {
            *self = Self::for_form(form);
        }
    }

    pub fn select(&mut self, form: &FormInfo, field_index: usize, value: &str) -> bool {
        let Some(field) = form.fields.get(field_index) else {
            return false;
        };
        if !field.options().iter().any(|option| option.value == value) {
            return false;
        }
        let Some(state) = self.fields.get_mut(field_index) else {
            return false;
        };
        if field.is_multi() {
            if let Some(index) = state.answers.iter().position(|item| item == value) {
                state.answers.remove(index);
            } else {
                state.answers.push(value.to_owned());
            }
        } else {
            state.answers = vec![value.to_owned()];
            state.custom_on = false;
        }
        true
    }

    pub fn set_custom(
        &mut self,
        form: &FormInfo,
        field_index: usize,
        text: impl Into<String>,
    ) -> bool {
        let Some(field) = form.fields.get(field_index) else {
            return false;
        };
        let Some(state) = self.fields.get_mut(field_index) else {
            return false;
        };
        state.custom = text.into();
        state.custom_on = true;
        if !field.is_multi() {
            state.answers.clear();
        }
        true
    }

    pub fn toggle_custom(&mut self, form: &FormInfo, field_index: usize, on: bool) -> bool {
        let Some(field) = form.fields.get(field_index) else {
            return false;
        };
        let Some(state) = self.fields.get_mut(field_index) else {
            return false;
        };
        state.custom_on = on;
        if !field.is_multi() && on {
            state.answers.clear();
        }
        true
    }

    pub fn shift_tab(&mut self, form: &FormInfo, delta: i32) {
        let count = form.fields.len();
        if count == 0 {
            self.tab = 0;
            return;
        }
        let next = self.tab as i64 + i64::from(delta);
        self.tab = next.clamp(0, count as i64 - 1) as usize;
    }

    pub fn current_field<'a>(&self, form: &'a FormInfo) -> Option<&'a FormField> {
        form.fields.get(self.tab)
    }

    pub fn current(&self) -> Option<&QuestionFieldState> {
        self.fields.get(self.tab)
    }

    /// 收集答案；必填项为空时返回 `None`。
    pub fn collect(&self, form: &FormInfo) -> Option<BTreeMap<String, Vec<String>>> {
        if self.fields.len() < form.fields.len() {
            return None;
        }
        let mut answers = BTreeMap::new();
        for (index, field) in form.fields.iter().enumerate() {
            let state = self.fields.get(index)?;
            let mut values = state.answers.clone();
            let custom = state.custom.trim();
            if state.custom_on && !custom.is_empty() {
                if field.is_multi() {
                    if !values.iter().any(|value| value.trim() == custom) {
                        values.push(custom.to_owned());
                    }
                } else {
                    values = vec![custom.to_owned()];
                }
            }
            if field.required() && values.is_empty() {
                return None;
            }
            if !values.is_empty() {
                answers.insert(field.key().to_owned(), values);
            }
        }
        Some(answers)
    }

    pub fn complete(&self, form: &FormInfo) -> bool {
        self.collect(form).is_some()
    }
}

/// 网页搜索停靠的回复类型。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WebSearchReply {
    Allow,
    Disable,
    ChooseProvider(String),
    RequestProviderForm(String),
}

/// 网页搜索表单的本地状态（对应 `requests/websearch.ts`）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WebSearchState {
    pub selected: String,
    pub sending: bool,
    pub error: bool,
    pub connected: bool,
}

impl WebSearchState {
    pub fn new() -> Self {
        Self {
            selected: "random".to_owned(),
            sending: false,
            error: false,
            connected: true,
        }
    }

    pub fn reset(&mut self) {
        self.selected = "random".to_owned();
        self.sending = false;
        self.error = false;
    }

    pub fn reset_selection(&mut self) {
        self.selected = "random".to_owned();
        self.error = false;
    }

    pub fn select(&mut self, value: impl Into<String>) {
        self.selected = value.into();
        self.error = false;
    }

    /// 表单是否携带 `provider` 字符串选项字段。
    pub fn provider_field(form: &FormInfo) -> Option<&FormField> {
        form.fields.iter().find(|field| {
            matches!(
                field,
                FormField::String { key, options, .. } if key == "provider" && !options.is_empty()
            )
        })
    }

    pub fn specific(form: &FormInfo) -> bool {
        Self::provider_field(form).is_some()
    }

    pub fn resolved_selection(&self, form: &FormInfo) -> Option<String> {
        let field = Self::provider_field(form)?;
        if field
            .options()
            .iter()
            .any(|option| option.value == self.selected)
        {
            return Some(self.selected.clone());
        }
        field.options().first().map(|option| option.value.clone())
    }

    pub fn reply(&self, form: &FormInfo, disable: bool) -> Option<WebSearchReply> {
        if Self::specific(form) {
            if disable {
                return None;
            }
            return self
                .resolved_selection(form)
                .map(WebSearchReply::ChooseProvider);
        }
        if disable {
            return Some(WebSearchReply::Disable);
        }
        if self.selected == "random" || self.selected.is_empty() {
            return Some(WebSearchReply::Allow);
        }
        Some(WebSearchReply::RequestProviderForm(self.selected.clone()))
    }

    pub fn submit(&mut self, form: &FormInfo, disable: bool) -> Option<WebSearchReply> {
        if self.sending || !self.connected {
            return None;
        }
        let reply = self.reply(form, disable)?;
        self.sending = true;
        self.error = false;
        Some(reply)
    }

    pub fn finish(&mut self, ok: bool) {
        self.sending = false;
        self.error = !ok;
    }
}

impl Default for WebSearchState {
    fn default() -> Self {
        Self::new()
    }
}

/// 回写给服务端的表单答复。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FormAnswer {
    Choice(String),
    Provider(String),
    Question(BTreeMap<String, Vec<String>>),
    Elicitation(BTreeMap<String, String>),
}

/// 供 runtime/client 提交的表单回执。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FormReply {
    pub session_id: SessionId,
    pub form_id: String,
    pub answer: FormAnswer,
}

/// 供 runtime/client 提交的权限答复。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PermissionDecision {
    pub session_id: SessionId,
    pub request_id: PermissionId,
    pub reply: PermissionReply,
}

/// 会话请求停靠模型：汇总权限、问题、网页搜索与 MCP 征询。
#[derive(Clone, Debug)]
pub struct RequestDock {
    permissions: Vec<PermissionRequest>,
    forms: Vec<FormInfo>,
    auto_approve_enabled: bool,
    auto_states: HashMap<PermissionId, AutoApproveState>,
    responding: Option<PermissionId>,
    pub question: QuestionState,
    pub websearch: WebSearchState,
    websearch_form_id: Option<String>,
}

impl RequestDock {
    pub fn new() -> Self {
        Self {
            permissions: Vec::new(),
            forms: Vec::new(),
            auto_approve_enabled: false,
            auto_states: HashMap::new(),
            responding: None,
            question: QuestionState::empty(),
            websearch: WebSearchState::new(),
            websearch_form_id: None,
        }
    }

    pub fn permissions(&self) -> &[PermissionRequest] {
        &self.permissions
    }

    pub fn forms(&self) -> &[FormInfo] {
        &self.forms
    }

    pub fn auto_approve_enabled(&self) -> bool {
        self.auto_approve_enabled
    }

    /// 切换自动审批；关闭时取消在途周期并返回需要清理的效果（取消定时器等）。
    pub fn set_auto_approve(&mut self, enabled: bool) -> Vec<(PermissionId, AutoApproveEffect)> {
        self.auto_approve_enabled = enabled;
        if enabled {
            return Vec::new();
        }
        let request_ids = self
            .permissions
            .iter()
            .map(|request| request.id.clone())
            .collect::<Vec<_>>();
        let mut effects = Vec::new();
        for request_id in request_ids {
            let Some(state) = self.auto_states.get(&request_id) else {
                continue;
            };
            if matches!(state, AutoApproveState::Pending | AutoApproveState::Replied) {
                continue;
            }
            let transition = transition_auto_approve(state, &AutoApproveEvent::Cancel);
            if transition.state == AutoApproveState::Pending {
                self.auto_states.remove(&request_id);
            } else {
                self.auto_states
                    .insert(request_id.clone(), transition.state);
            }
            for effect in transition.effects {
                effects.push((request_id.clone(), effect));
            }
        }
        effects
    }

    pub fn responding(&self) -> Option<&PermissionId> {
        self.responding.as_ref()
    }

    pub fn on_permission_requested(&mut self, request: PermissionRequest) {
        if !self.permissions.iter().any(|item| item.id == request.id) {
            self.permissions.push(request.clone());
        }
        self.auto_states
            .entry(request.id)
            .or_insert_with(initial_auto_approve_state);
    }

    /// 移除已解决的权限请求，并返回自动审批需要清理的效果（如取消重试定时器）。
    pub fn on_permission_resolved(&mut self, request_id: &PermissionId) -> Vec<AutoApproveEffect> {
        self.permissions.retain(|item| &item.id != request_id);
        if self.responding.as_ref() == Some(request_id) {
            self.responding = None;
        }
        match self.auto_states.remove(request_id) {
            Some(state) => transition_auto_approve(&state, &AutoApproveEvent::Resolved).effects,
            None => Vec::new(),
        }
    }

    /// 应用自动审批事件并返回驱动需要执行的动作。
    pub fn apply_auto_event(
        &mut self,
        request_id: &PermissionId,
        event: &AutoApproveEvent,
    ) -> Vec<AutoApproveEffect> {
        let Some(state) = self.auto_states.get(request_id) else {
            return Vec::new();
        };
        let transition = transition_auto_approve(state, event);
        self.auto_states
            .insert(request_id.clone(), transition.state);
        transition.effects
    }

    /// 为所有仍处于 `pending` 的权限请求发起一轮自动审批。
    pub fn approve_pending(&mut self, run_id: &str) -> Vec<(PermissionId, AutoApproveEffect)> {
        let requests = self.permissions.clone();
        let mut effects = Vec::new();
        for request in requests {
            let state = self
                .auto_states
                .get(&request.id)
                .cloned()
                .unwrap_or_else(initial_auto_approve_state);
            let event = AutoApproveEvent::Approve {
                session_id: request.session_id.clone(),
                project_id: None,
                run_id: run_id.to_owned(),
            };
            let transition = transition_auto_approve(&state, &event);
            self.auto_states
                .insert(request.id.clone(), transition.state);
            for effect in transition.effects {
                effects.push((request.id.clone(), effect));
            }
        }
        effects
    }

    pub fn permission_needs_user(&self, request: &PermissionRequest) -> bool {
        match self.auto_states.get(&request.id) {
            Some(state) => needs_user(state, self.auto_approve_enabled),
            None => needs_user(&AutoApproveState::Pending, self.auto_approve_enabled),
        }
    }

    pub fn active_permission(&self) -> Option<&PermissionRequest> {
        self.permissions
            .iter()
            .find(|request| self.permission_needs_user(request))
    }

    /// 记录用户对当前权限请求的决定；正在提交或无需用户处理时返回 `None`。
    pub fn decide_permission(
        &mut self,
        request_id: &PermissionId,
        reply: PermissionReply,
    ) -> Option<PermissionDecision> {
        let request = self
            .permissions
            .iter()
            .find(|item| &item.id == request_id)?
            .clone();
        if self.responding.as_ref() == Some(request_id) || !self.permission_needs_user(&request) {
            return None;
        }
        self.responding = Some(request_id.clone());
        Some(PermissionDecision {
            session_id: request.session_id,
            request_id: request.id,
            reply,
        })
    }

    /// 请求提交失败时清除“提交中”状态，允许用户重试。
    pub fn finish_permission(&mut self, request_id: &PermissionId) {
        if self.responding.as_ref() == Some(request_id) {
            self.responding = None;
        }
    }

    pub fn on_form_created(&mut self, form: FormInfo) {
        if let Some(existing) = self.forms.iter_mut().find(|item| item.id == form.id) {
            *existing = form;
        } else {
            self.forms.push(form);
        }
        self.sync();
    }

    pub fn on_form_cancelled(&mut self, form_id: &str) {
        self.forms.retain(|item| item.id != form_id);
        self.sync();
    }

    pub fn on_form_replied(&mut self, form_id: &str) {
        self.forms.retain(|item| item.id != form_id);
        self.sync();
    }

    /// 同步表单派生的选择状态；表单 id 或类别变化时重置对应草稿。
    pub fn sync(&mut self) {
        if let Some(form) = self
            .forms
            .iter()
            .rev()
            .find(|item| item.kind == FormKind::Question)
        {
            self.question.sync(form);
        }
        let next_websearch = self
            .forms
            .iter()
            .rev()
            .find(|item| item.kind == FormKind::WebSearchProvider)
            .cloned();
        let next_id = next_websearch.as_ref().map(|form| form.id.clone());
        if self.websearch_form_id != next_id {
            self.websearch_form_id = next_id;
            let specific = next_websearch
                .as_ref()
                .is_some_and(WebSearchState::specific);
            if !specific {
                self.websearch.reset_selection();
            }
        }
    }

    /// 最新的问题表单优先展示；同类别的新表单会顶替旧表单进入停靠。
    pub fn active_question(&self) -> Option<&FormInfo> {
        self.forms
            .iter()
            .rev()
            .find(|item| item.kind == FormKind::Question)
    }

    pub fn active_websearch(&self) -> Option<&FormInfo> {
        self.forms
            .iter()
            .rev()
            .find(|item| item.kind == FormKind::WebSearchProvider)
    }

    pub fn active_elicitation(&self) -> Option<&FormInfo> {
        self.forms
            .iter()
            .rev()
            .find(|item| item.kind == FormKind::McpElicitation)
    }

    pub fn blocked(&self) -> bool {
        self.active_permission().is_some()
            || self.active_question().is_some()
            || self.active_websearch().is_some()
            || self.active_elicitation().is_some()
    }

    pub fn select_question_option(&mut self, field_index: usize, value: &str) -> bool {
        let Some(form) = self.active_question().cloned() else {
            return false;
        };
        self.question.select(&form, field_index, value)
    }

    pub fn set_question_custom(&mut self, field_index: usize, text: impl Into<String>) -> bool {
        let Some(form) = self.active_question().cloned() else {
            return false;
        };
        self.question.set_custom(&form, field_index, text)
    }

    pub fn toggle_question_custom(&mut self, field_index: usize, on: bool) -> bool {
        let Some(form) = self.active_question().cloned() else {
            return false;
        };
        self.question.toggle_custom(&form, field_index, on)
    }

    pub fn shift_question_tab(&mut self, delta: i32) {
        let Some(form) = self.active_question().cloned() else {
            return;
        };
        self.question.shift_tab(&form, delta);
    }

    pub fn submit_question(&mut self) -> Option<FormReply> {
        let form = self.active_question()?.clone();
        let answers = self.question.collect(&form)?;
        Some(FormReply {
            session_id: form.session_id,
            form_id: form.id,
            answer: FormAnswer::Question(answers),
        })
    }

    pub fn select_websearch(&mut self, value: impl Into<String>) {
        self.websearch.select(value);
    }

    pub fn submit_websearch(&mut self, disable: bool) -> Option<FormReply> {
        let form = self.active_websearch()?.clone();
        let reply = self.websearch.submit(&form, disable)?;
        let answer = match reply {
            WebSearchReply::Allow => FormAnswer::Choice("allow".to_owned()),
            WebSearchReply::Disable => FormAnswer::Choice("disable".to_owned()),
            WebSearchReply::ChooseProvider(provider) => FormAnswer::Provider(provider),
            WebSearchReply::RequestProviderForm(_provider) => {
                FormAnswer::Choice("choose".to_owned())
            }
        };
        Some(FormReply {
            session_id: form.session_id,
            form_id: form.id,
            answer,
        })
    }

    pub fn finish_websearch(&mut self, ok: bool) {
        self.websearch.finish(ok);
    }
}

impl Default for RequestDock {
    fn default() -> Self {
        Self::new()
    }
}

/// 把请求停靠投影成当前最优先的渲染视图；没有待处理请求时返回 `None`。
pub fn project<'a>(dock: &'a RequestDock) -> Option<DockView<'a>> {
    if let Some(request) = dock.active_permission() {
        return Some(DockView::Permission(PermissionDockView {
            request_id: request.id.as_str(),
            session_id: request.session_id.as_str(),
            action: &request.action,
            resources: &request.resources,
            responding: dock.responding().is_some_and(|id| id == &request.id),
        }));
    }
    if let Some(form) = dock.active_question() {
        return Some(DockView::Question(project_question(form, &dock.question)));
    }
    if let Some(form) = dock.active_websearch() {
        return Some(DockView::WebSearch(project_websearch(
            form,
            &dock.websearch,
        )));
    }
    let form = dock.active_elicitation()?;
    Some(DockView::Elicitation(project_elicitation(form)))
}

fn project_question<'a>(form: &'a FormInfo, state: &'a QuestionState) -> QuestionDockView<'a> {
    let total = form.fields.len();
    let tab = state.tab.min(total.saturating_sub(1));
    let field_state = state.fields.get(tab);
    let selected = field_state
        .map(|item| item.answers.as_slice())
        .unwrap_or(&[]);
    QuestionDockView {
        form_id: &form.id,
        session_id: form.session_id.as_str(),
        title: &form.title,
        total,
        tab,
        field: form.fields.get(tab).map(|field| QuestionFieldView {
            label: field.label(),
            required: field.required(),
            multi: field.is_multi(),
            options: field
                .options()
                .iter()
                .map(|option| QuestionOptionView {
                    value: &option.value,
                    label: &option.label,
                    selected: selected.iter().any(|value| value == &option.value),
                })
                .collect(),
        }),
        custom: field_state.map_or("", |item| item.custom.as_str()),
        custom_on: field_state.is_some_and(|item| item.custom_on),
        complete: state.complete(form),
        unavailable: Some(FORM_UNAVAILABLE),
    }
}

fn project_websearch<'a>(form: &'a FormInfo, state: &'a WebSearchState) -> WebSearchDockView<'a> {
    let specific = WebSearchState::specific(form);
    let resolved = state.resolved_selection(form);
    let options = if specific {
        WebSearchState::provider_field(form).map(|field| {
            field
                .options()
                .iter()
                .map(|option| WebSearchOptionView {
                    value: &option.value,
                    label: &option.label,
                    selected: resolved.as_deref() == Some(option.value.as_str()),
                })
                .collect()
        })
    } else {
        None
    };
    WebSearchDockView {
        description: form.description.as_deref(),
        specific,
        resolved: resolved.is_some(),
        options,
        sending: state.sending,
        connected: state.connected,
        error: state.error,
        unavailable: Some(FORM_UNAVAILABLE),
    }
}

fn project_elicitation<'a>(form: &'a FormInfo) -> ElicitationDockView<'a> {
    ElicitationDockView {
        title: &form.title,
        description: form.description.as_deref(),
        fields: form
            .fields
            .iter()
            .map(|field| ElicitationFieldView {
                label: field.label(),
                required: field.required(),
            })
            .collect(),
    }
}
