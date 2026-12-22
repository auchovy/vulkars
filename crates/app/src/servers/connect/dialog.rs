// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use gpui::{App, Context, FocusHandle, IntoElement, KeyDownEvent, Render, Window};

use crate::servers::view::connect::{DialogAction, DialogView, FieldKind, FieldView, FormField};
use theme::Theme;

use super::error::{ServerConnectErrorContext, ServerConnectSurface};
use super::machine::transition_server_connect;
use super::state::{
    ConnectMethod, ServerConnectEffect, ServerConnectEvent, ServerConnectField, ServerConnectState,
    ServerConnectStatus, ServerConnectTarget, create_server_connect_state,
};
use super::view::{ServerConnectView, select_server_connect_view};
use super::{field_kind, server_field};

pub struct ServerConnectDialog {
    state: ServerConnectState,
    page_href: Option<String>,
    link_focus: FocusHandle,
    url_focus: FocusHandle,
    name_focus: FocusHandle,
    password_focus: FocusHandle,
    pending_effects: Vec<ServerConnectEffect>,
    /// 每次启动或取消超时都会递增，旧定时任务据此失效。
    timeout_generation: u64,
}

impl ServerConnectDialog {
    pub fn new(cx: &mut Context<Self>, target: ServerConnectTarget) -> Self {
        Self {
            state: create_server_connect_state(target),
            page_href: None,
            link_focus: cx.focus_handle(),
            url_focus: cx.focus_handle(),
            name_focus: cx.focus_handle(),
            password_focus: cx.focus_handle(),
            pending_effects: Vec::new(),
            timeout_generation: 0,
        }
    }

    pub fn demo(cx: &mut Context<Self>) -> Self {
        Self::new(cx, ServerConnectTarget::Add)
    }

    pub fn with_page_href(mut self, page_href: Option<String>) -> Self {
        self.page_href = page_href;
        self
    }

    pub fn state(&self) -> &ServerConnectState {
        &self.state
    }

    pub fn view(&self) -> ServerConnectView {
        select_server_connect_view(
            &self.state,
            &ServerConnectErrorContext {
                surface: ServerConnectSurface::Dialog,
                page_href: self.page_href.as_deref(),
            },
        )
    }

    pub fn dispatch(
        &mut self,
        event: ServerConnectEvent,
        cx: &mut Context<Self>,
    ) -> Vec<ServerConnectEffect> {
        let transition = transition_server_connect(&self.state, event);
        self.state = transition.state;
        cx.notify();
        transition.effects
    }

    /// 取走界面动作产生、等待宿主处理的副作用。
    pub fn take_effects(&mut self) -> Vec<ServerConnectEffect> {
        std::mem::take(&mut self.pending_effects)
    }

    /// 持久化失败时把已关闭的表单恢复为编辑态，保留原输入。
    pub fn fail_save(&mut self, cx: &mut Context<Self>) {
        let form = match &self.state {
            ServerConnectState::Closed { form } => form.clone(),
            _ => return,
        };
        self.state = ServerConnectState::Editing { form, error: None };
        cx.notify();
    }

    fn dispatch_ui(&mut self, event: ServerConnectEvent, cx: &mut Context<Self>) {
        let effects = self.dispatch(event, cx);
        for effect in effects {
            match effect {
                // 超时定时器归对话框自己管理，宿主不需要再处理。
                ServerConnectEffect::TimerStart {
                    attempt,
                    timeout_ms,
                } => self.start_timeout(attempt, timeout_ms, cx),
                ServerConnectEffect::TimerStop => {
                    self.timeout_generation = self.timeout_generation.wrapping_add(1);
                }
                effect => self.pending_effects.push(effect),
            }
        }
    }

    fn start_timeout(&mut self, attempt: u32, timeout_ms: u64, cx: &mut Context<Self>) {
        self.timeout_generation = self.timeout_generation.wrapping_add(1);
        let generation = self.timeout_generation;
        let duration = std::time::Duration::from_millis(timeout_ms);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(duration).await;
            let _ = this.update(cx, |dialog, cx| {
                if dialog.timeout_generation == generation
                    && dialog.state.status() == ServerConnectStatus::Submitting
                    && dialog.state.attempt() == attempt
                {
                    dialog.dispatch_ui(ServerConnectEvent::SubmitTimedOut { attempt }, cx);
                }
            });
        })
        .detach();
    }

    fn focus_for(&self, field: ServerConnectField) -> &FocusHandle {
        match field {
            ServerConnectField::Link => &self.link_focus,
            ServerConnectField::Url => &self.url_focus,
            ServerConnectField::Name => &self.name_focus,
            ServerConnectField::Password => &self.password_focus,
        }
    }

    fn field_value(&self, field: ServerConnectField) -> String {
        let draft = self.state.draft();

        match field {
            ServerConnectField::Link => draft.link.clone(),
            ServerConnectField::Url => draft.url.clone(),
            ServerConnectField::Name => draft.name.clone(),
            ServerConnectField::Password => draft.password.clone(),
        }
    }

    fn on_field_key(
        &mut self,
        field: ServerConnectField,
        event: &KeyDownEvent,
        cx: &mut Context<Self>,
    ) {
        let view = self.view();

        if view.disabled {
            return;
        }

        let key = event.keystroke.key.to_lowercase();

        if key == "enter" || key == "return" {
            if view.can_submit {
                self.dispatch_ui(ServerConnectEvent::Submitted, cx);
            }
            return;
        }

        if key == "backspace" {
            let mut value = self.field_value(field);

            if value.pop().is_some() {
                self.dispatch_ui(ServerConnectEvent::FieldChanged { field, value }, cx);
            }
            return;
        }

        if key == "escape" {
            return;
        }

        if let Some(ch) = event.keystroke.key_char.as_deref() {
            if !ch.is_empty() && !ch.chars().any(|ch| ch.is_control()) {
                let mut value = self.field_value(field);
                value.push_str(ch);
                self.dispatch_ui(ServerConnectEvent::FieldChanged { field, value }, cx);
            }
        }
    }

    fn handle_action(&mut self, action: DialogAction, cx: &mut Context<Self>) {
        match action {
            DialogAction::Submit => {
                let view = self.view();

                if !view.disabled && view.can_submit {
                    self.dispatch_ui(ServerConnectEvent::Submitted, cx);
                }
            }
            DialogAction::ToggleMethod => {
                let next = match self.state.draft().method {
                    ConnectMethod::Password => ConnectMethod::Link,
                    ConnectMethod::Link => ConnectMethod::Password,
                };
                self.dispatch_ui(ServerConnectEvent::MethodChanged { method: next }, cx);
            }
            DialogAction::Cancel => {
                self.dispatch_ui(ServerConnectEvent::Disposed, cx);
            }
        }
    }
}

impl Render for ServerConnectDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::from_appearance(window.appearance());
        let view = self.view();

        if self.state.status() == ServerConnectStatus::Closed {
            return crate::servers::view::connect::closed(&theme);
        }

        let is_password = view.draft.method == ConnectMethod::Password;
        let title = match self.state.target() {
            ServerConnectTarget::Add => "添加服务器",
            ServerConnectTarget::Edit { .. } => "编辑服务器",
            ServerConnectTarget::Connect { .. } => "连接服务器",
        };
        let submit_label = if view.busy {
            "正在检查…"
        } else {
            match self.state.target() {
                ServerConnectTarget::Add => "添加服务器",
                ServerConnectTarget::Edit { .. } => "保存",
                ServerConnectTarget::Connect { .. } => "连接",
            }
        };
        let error_field = view.error_field;

        let specs: Vec<(
            ServerConnectField,
            &'static str,
            &'static str,
            Option<&'static str>,
        )> = if is_password {
            vec![
                (
                    ServerConnectField::Url,
                    "服务器 URL",
                    "http://localhost:4096",
                    None,
                ),
                (
                    ServerConnectField::Name,
                    "服务器名称（可选）",
                    "Localhost",
                    None,
                ),
                (
                    ServerConnectField::Password,
                    "密码（可选）",
                    "密码",
                    Some(
                        "留空可查看密码；密码可在服务器上运行 vulkara service get password 获取。",
                    ),
                ),
            ]
        } else {
            vec![
                (
                    ServerConnectField::Link,
                    "配对链接",
                    "http://192.168.1.2:4096/auth/connect/…",
                    None,
                ),
                (
                    ServerConnectField::Name,
                    "服务器名称（可选）",
                    "Localhost",
                    None,
                ),
            ]
        };

        let owned: Vec<_> = specs
            .into_iter()
            .map(|spec| {
                let value = self.field_value(spec.0);
                (spec, value)
            })
            .collect();
        let fields: Vec<FormField<'_>> = owned
            .iter()
            .map(|((field, label, placeholder, hint), value)| {
                let empty = value.is_empty();
                let invalid = error_field == Some(*field);
                let error = (invalid && *field != ServerConnectField::Name)
                    .then(|| view.error.as_deref())
                    .flatten();
                FormField {
                    kind: field_kind(*field),
                    view: FieldView {
                        id: format!("server-dialog-{}", field.id()).into(),
                        label,
                        shown: if empty { placeholder } else { value.as_str() },
                        empty,
                        invalid,
                        focus: self.focus_for(*field),
                    },
                    hint: *hint,
                    error,
                }
            })
            .collect();

        let (method_prompt, method_action) = if is_password {
            ("有配对链接？", "使用配对链接")
        } else {
            ("没有配对链接？", "使用密码")
        };
        let view = DialogView {
            title,
            submit_label,
            signed_out: view.signed_out,
            fields: &fields,
            disabled: view.disabled,
            can_submit: view.can_submit,
            method_prompt,
            method_action,
            notice: view.notice.as_deref(),
        };

        let weak = cx.weak_entity();
        let on_action = move |action: DialogAction, _window: &mut Window, cx: &mut App| {
            let _ = weak.update(cx, |dialog, cx| dialog.handle_action(action, cx));
        };
        let weak = cx.weak_entity();
        let on_field_key =
            move |kind: FieldKind, event: &KeyDownEvent, _window: &mut Window, cx: &mut App| {
                let _ = weak.update(cx, |dialog, cx| {
                    dialog.on_field_key(server_field(kind), event, cx);
                });
            };

        crate::servers::view::connect::dialog(&theme, &view, on_action, on_field_key)
    }
}
