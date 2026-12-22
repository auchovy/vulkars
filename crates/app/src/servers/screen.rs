// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 连接服务器屏幕（对应 `packages/app/src/servers/connect/screen.tsx`）。

use gpui::{App, Context, Entity, FocusHandle, IntoElement, KeyDownEvent, Render, Window};

use crate::servers::view::connect::{FieldKind, FieldView, FormField, ScreenAction, ScreenView};
use theme::Theme;

use crate::navigation::{Navigation, Route};

use super::connect::{
    ConnectMethod, ServerConnectEffect, ServerConnectErrorContext, ServerConnectEvent,
    ServerConnectField, ServerConnectState, ServerConnectSurface, ServerConnectTarget,
    ServerConnectView, create_server_connect_state, select_server_connect_view, server_field,
    transition_server_connect,
};

pub struct ConnectScreen {
    navigation: Entity<Navigation>,
    state: ServerConnectState,
    link_focus: FocusHandle,
    url_focus: FocusHandle,
    password_focus: FocusHandle,
    pending_effects: Vec<ServerConnectEffect>,
    /// 每次启动或取消超时都会递增，旧定时任务据此失效。
    timeout_generation: u64,
}

impl ConnectScreen {
    pub fn new(cx: &mut Context<Self>, navigation: Entity<Navigation>) -> Self {
        let url = match navigation.read(cx).route() {
            Route::Connect { url } => url.clone(),
            _ => None,
        };

        let screen = Self {
            navigation,
            state: create_server_connect_state(ServerConnectTarget::Connect { url }),
            link_focus: cx.focus_handle(),
            url_focus: cx.focus_handle(),
            password_focus: cx.focus_handle(),
            pending_effects: Vec::new(),
            timeout_generation: 0,
        };

        cx.observe(&screen.navigation, |this, navigation, cx| {
            let route = navigation.read(cx).route().clone();
            this.sync_route(&route, cx);
        })
        .detach();

        screen
    }

    /// 路由里的目标地址改变时重新开始一次连接，旧的错误和草稿不会带到新地址。
    fn sync_route(&mut self, route: &Route, cx: &mut Context<Self>) {
        let Route::Connect { url } = route else {
            return;
        };
        let ServerConnectTarget::Connect { url: current } = self.state.target() else {
            return;
        };

        if current != url {
            self.state =
                create_server_connect_state(ServerConnectTarget::Connect { url: url.clone() });
            self.pending_effects.clear();
            self.timeout_generation = self.timeout_generation.wrapping_add(1);
            cx.notify();
        }
    }

    pub fn state(&self) -> &ServerConnectState {
        &self.state
    }

    pub fn view(&self) -> ServerConnectView {
        select_server_connect_view(
            &self.state,
            &ServerConnectErrorContext {
                surface: ServerConnectSurface::Screen,
                page_href: None,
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

    /// 取走界面动作产生、等待驱动层处理的副作用。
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
                // 超时定时器归屏幕自己管理，驱动层不需要再处理。
                ServerConnectEffect::TimerStart {
                    attempt,
                    timeout_ms,
                } => self.start_timeout(attempt, timeout_ms, cx),
                ServerConnectEffect::TimerStop => {
                    self.timeout_generation = self.timeout_generation.wrapping_add(1);
                }
                // 关闭连接页时离开当前路由；保存与连接请求仍留给驱动层。
                ServerConnectEffect::Close { .. } => self.leave(cx),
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
            let _ = this.update(cx, |screen, cx| {
                if screen.timeout_generation == generation
                    && screen.state.status() == super::connect::ServerConnectStatus::Submitting
                    && screen.state.attempt() == attempt
                {
                    screen.dispatch_ui(ServerConnectEvent::SubmitTimedOut { attempt }, cx);
                }
            });
        })
        .detach();
    }

    fn leave(&mut self, cx: &mut Context<Self>) {
        self.navigation.update(cx, |navigation, cx| {
            if !navigation.back(cx) {
                navigation.navigate(Route::NewSession { draft_id: None }, cx);
            }
        });
    }

    fn focus_for(&self, field: ServerConnectField) -> &FocusHandle {
        match field {
            ServerConnectField::Link => &self.link_focus,
            ServerConnectField::Url | ServerConnectField::Name => &self.url_focus,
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

    fn handle_action(&mut self, action: ScreenAction, cx: &mut Context<Self>) {
        match action {
            ScreenAction::Submit => {
                let view = self.view();

                if !view.disabled && view.can_submit {
                    self.dispatch_ui(ServerConnectEvent::Submitted, cx);
                }
            }
            ScreenAction::ToggleMethod => {
                let next = match self.state.draft().method {
                    ConnectMethod::Password => ConnectMethod::Link,
                    ConnectMethod::Link => ConnectMethod::Password,
                };
                self.dispatch_ui(ServerConnectEvent::MethodChanged { method: next }, cx);
            }
            ScreenAction::Back => self.leave(cx),
        }
    }
}

impl Render for ConnectScreen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::from_appearance(window.appearance());
        let view = self.view();

        if self.state.status() == super::connect::ServerConnectStatus::Closed {
            return crate::servers::view::connect::closed(&theme);
        }

        let is_password = view.draft.method == ConnectMethod::Password;
        let description = if is_password {
            "输入服务器的地址和密码，然后连接。"
        } else {
            "粘贴配对链接，或扫描服务器上的二维码。"
        };
        let error_field = view.error_field;

        let mut data: Vec<(
            FieldKind,
            ServerConnectField,
            &'static str,
            &'static str,
            String,
            Option<&'static str>,
        )> = Vec::new();
        if is_password {
            data.push((
                FieldKind::Url,
                ServerConnectField::Url,
                "服务器 URL",
                "http://localhost:4096",
                self.field_value(ServerConnectField::Url),
                None,
            ));
            data.push((
                FieldKind::Password,
                ServerConnectField::Password,
                "密码（可选）",
                "密码",
                self.field_value(ServerConnectField::Password),
                Some("留空可查看密码；密码可在服务器上运行 vulkara service get password 获取。"),
            ));
        } else {
            data.push((
                FieldKind::Link,
                ServerConnectField::Link,
                "配对链接",
                "http://192.168.1.2:4096/auth/connect/…",
                self.field_value(ServerConnectField::Link),
                None,
            ));
        }

        let fields: Vec<FormField<'_>> = data
            .iter()
            .map(|(kind, field, label, placeholder, value, hint)| {
                let empty = value.is_empty();
                FormField {
                    kind: *kind,
                    view: FieldView {
                        id: format!("server-connect-{}", field.id()).into(),
                        label,
                        shown: if empty { placeholder } else { value.as_str() },
                        empty,
                        invalid: error_field == Some(*field),
                        focus: self.focus_for(*field),
                    },
                    hint: *hint,
                    error: None,
                }
            })
            .collect();

        let (method_prompt, method_action) = if is_password {
            ("有配对链接？", "使用配对链接")
        } else {
            ("没有配对链接？", "使用密码")
        };

        let view = ScreenView {
            description,
            fields: &fields,
            disabled: view.disabled,
            can_submit: view.can_submit,
            busy: view.busy,
            error: view.error.as_deref(),
            method_prompt,
            method_action,
            pair_hint: !is_password,
            notice: view.notice.as_deref(),
        };

        let weak = cx.weak_entity();
        let on_action = move |action: ScreenAction, _window: &mut Window, cx: &mut App| {
            let _ = weak.update(cx, |screen, cx| screen.handle_action(action, cx));
        };
        let weak = cx.weak_entity();
        let on_field_key =
            move |kind: FieldKind, event: &KeyDownEvent, _window: &mut Window, cx: &mut App| {
                let _ = weak.update(cx, |screen, cx| {
                    screen.on_field_key(server_field(kind), event, cx);
                });
            };

        crate::servers::view::connect::screen(&theme, &view, on_action, on_field_key)
    }
}
