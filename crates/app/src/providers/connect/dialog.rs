// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use gpui::{App, Context, FocusHandle, IntoElement, KeyDownEvent, Render, Window};

use ui::providers::connect::{
    ConnectAction, ConnectDialogView, InputView, ScreenView,
};
use ui::theme::Theme;

use super::model::{
    IntegrationInfo, IntegrationMethod, ProviderCatalog, connect_methods, provider_form_defaults,
};
use super::state::{
    EntryError, ProviderAuthorization, ProviderConnectEffect, ProviderConnectEvent,
    ProviderConnectState, ProviderConnectStatus, start_provider_connect,
    transition_provider_connect,
};
use super::view::{
    ProviderConnectScreen, ProviderConnectView, select_provider_connect_view,
};

pub struct ConnectDialog {
    provider_id: String,
    provider_name: String,
    state: ProviderConnectState,
    entry_value: String,
    entry_focus: FocusHandle,
}

impl ConnectDialog {
    /// 以已加载的目录打开对话框；`manual` 让方法列表等待用户选择，避免自动进入登录步骤。
    pub fn new(
        cx: &mut Context<Self>,
        provider_id: impl Into<String>,
        catalog: ProviderCatalog,
    ) -> Self {
        let provider_id = provider_id.into();
        let provider_name = catalog
            .integration
            .as_ref()
            .map(|integration| integration.name.clone())
            .unwrap_or_else(|| provider_id.clone());
        let initial = start_provider_connect();
        let transition = transition_provider_connect(
            &initial.state,
            ProviderConnectEvent::IntegrationLoaded {
                attempt: 0,
                catalog,
                manual: true,
            },
        );

        Self {
            provider_id,
            provider_name,
            state: transition.state,
            entry_value: String::new(),
            entry_focus: cx.focus_handle(),
        }
    }

    pub fn demo(cx: &mut Context<Self>) -> Self {
        let integration = IntegrationInfo {
            id: "openai".to_string(),
            name: "OpenAI".to_string(),
            methods: vec![
                IntegrationMethod::oauth("oauth", "使用浏览器登录"),
                IntegrationMethod::key("API 密钥"),
            ],
        };
        let catalog = ProviderCatalog {
            integration: Some(integration.clone()),
            methods: connect_methods(&integration),
        };

        Self::new(cx, "openai", catalog)
    }

    pub fn provider_id(&self) -> &str {
        &self.provider_id
    }

    pub fn provider_name(&self) -> &str {
        &self.provider_name
    }

    pub fn state(&self) -> &ProviderConnectState {
        &self.state
    }

    pub fn view(&self) -> ProviderConnectView {
        select_provider_connect_view(&self.state)
    }

    pub fn dispatch(
        &mut self,
        event: ProviderConnectEvent,
        cx: &mut Context<Self>,
    ) -> Vec<ProviderConnectEffect> {
        let transition = transition_provider_connect(&self.state, event);
        self.state = transition.state;
        cx.notify();
        transition.effects
    }

    pub fn select(&mut self, index: usize, cx: &mut Context<Self>) -> Vec<ProviderConnectEffect> {
        self.dispatch(ProviderConnectEvent::MethodSelected { index }, cx)
    }

    pub fn submit_entry(
        &mut self,
        value: String,
        cx: &mut Context<Self>,
    ) -> Vec<ProviderConnectEffect> {
        self.entry_value.clear();
        self.dispatch(ProviderConnectEvent::EntrySubmitted { value }, cx)
    }

    pub fn open_browser(&mut self, cx: &mut Context<Self>) -> Vec<ProviderConnectEffect> {
        self.dispatch(ProviderConnectEvent::BrowserOpen, cx)
    }

    pub fn retry(&mut self, cx: &mut Context<Self>) -> Vec<ProviderConnectEffect> {
        self.dispatch(ProviderConnectEvent::Retry, cx)
    }

    pub fn refresh(&mut self, cx: &mut Context<Self>) -> Vec<ProviderConnectEffect> {
        self.dispatch(ProviderConnectEvent::Refresh, cx)
    }

    pub fn back(&mut self, cx: &mut Context<Self>) -> Vec<ProviderConnectEffect> {
        self.dispatch(ProviderConnectEvent::Back, cx)
    }

    pub fn dispose(&mut self, cx: &mut Context<Self>) -> Vec<ProviderConnectEffect> {
        self.dispatch(ProviderConnectEvent::Disposed, cx)
    }
}

impl ConnectDialog {
    fn handle_action(&mut self, action: ConnectAction, cx: &mut Context<Self>) {
        match action {
            ConnectAction::Select(index) => {
                self.select(index, cx);
            }
            ConnectAction::Retry => {
                self.retry(cx);
            }
            ConnectAction::SubmitForm => {
                let view = self.view();
                let fields = view.method.and_then(|method| method.form).unwrap_or_default();
                let answer = provider_form_defaults(Some(&fields));
                self.dispatch(ProviderConnectEvent::FormSubmitted { answer }, cx);
            }
            ConnectAction::OpenBrowser => {
                self.open_browser(cx);
            }
            ConnectAction::SubmitEntry => {
                let value = self.entry_value.clone();
                self.submit_entry(value, cx);
            }
            ConnectAction::Back => {
                self.back(cx);
            }
        }
    }

    fn on_entry_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        if self.view().submitting {
            return;
        }

        let key = event.keystroke.key.to_lowercase();

        if key == "backspace" {
            if self.entry_value.pop().is_some() {
                cx.notify();
            }
            return;
        }

        if key == "enter" {
            let value = self.entry_value.clone();
            self.submit_entry(value, cx);
            return;
        }

        if let Some(ch) = event.keystroke.key_char.as_deref() {
            if !ch.is_empty() && !ch.chars().any(|c| c.is_control()) {
                self.entry_value.push_str(ch);
                cx.notify();
            }
        }
    }
}

impl Render for ConnectDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::from_appearance(window.appearance());
        let view = self.view();
        let title = format!("连接 {}", self.provider_name);
        let method_labels: Vec<&str> = view
            .methods
            .iter()
            .map(|method| method.label_text())
            .collect();
        let key_description = format!("输入 {} 的 API 密钥。", self.provider_name);
        let code_description = format!("在浏览器完成 {} 登录后，粘贴授权码。", self.provider_name);
        let browser_description = format!("在浏览器中完成 {} 的登录。", self.provider_name);
        let key_error = entry_error_label(&view.entry_error, false);
        let code_error = entry_error_label(&view.entry_error, true);
        let browser_code = view.authorization.as_ref().and_then(authorization_code);
        let command_output = view.command_output.trim().to_string();
        let form_title = {
            let fields = view.method.clone().and_then(|method| method.form).unwrap_or_default();
            fields
                .iter()
                .find(|field| !field.hidden)
                .and_then(|field| field.title.clone().or_else(|| Some(field.key.clone())))
                .unwrap_or_else(|| "填写配置".to_string())
        };
        let code_method_label = view
            .method
            .as_ref()
            .map_or("OAuth", |method| method.label_text());
        let submitting = view.submitting;
        let can_back = view.method_index.is_some()
            && view.status != ProviderConnectStatus::Connected
            && view.screen != ProviderConnectScreen::Methods;

        let screen = match view.screen {
            ProviderConnectScreen::Methods => ScreenView::Methods {
                methods: &method_labels,
            },
            ProviderConnectScreen::EnvironmentOnly => ScreenView::EnvironmentOnly,
            ProviderConnectScreen::Busy => ScreenView::Busy,
            ProviderConnectScreen::Failed => ScreenView::Failed {
                error: view.error.as_deref().unwrap_or_default(),
            },
            ProviderConnectScreen::Form => ScreenView::Form { title: &form_title },
            ProviderConnectScreen::Key => ScreenView::Key {
                description: &key_description,
                input: InputView {
                    value: &self.entry_value,
                    placeholder: "API 密钥",
                    read_only: submitting,
                    focus: &self.entry_focus,
                },
                submitting,
                error: key_error.as_deref(),
            },
            ProviderConnectScreen::Code => ScreenView::Code {
                description: &code_description,
                input: InputView {
                    value: &self.entry_value,
                    placeholder: code_method_label,
                    read_only: submitting,
                    focus: &self.entry_focus,
                },
                submitting,
                error: code_error.as_deref(),
            },
            ProviderConnectScreen::Browser => ScreenView::Browser {
                description: &browser_description,
                status: if view.browser_failed {
                    "浏览器未能打开，请手动复制链接或重新打开。"
                } else {
                    "正在等待浏览器完成登录…"
                },
                code: browser_code.as_deref(),
            },
            ProviderConnectScreen::Command => ScreenView::Command {
                output: &command_output,
                status: "等待命令行登录完成…",
            },
        };

        let view = ConnectDialogView {
            title: &title,
            can_back,
            screen,
        };
        let weak = cx.weak_entity();
        let on_action = move |action: ConnectAction, _window: &mut Window, cx: &mut App| {
            let _ = weak.update(cx, |dialog, cx| dialog.handle_action(action, cx));
        };
        let weak = cx.weak_entity();
        let on_entry_key = move |event: &KeyDownEvent, _window: &mut Window, cx: &mut App| {
            let _ = weak.update(cx, |dialog, cx| dialog.on_entry_key(event, cx));
        };

        ui::providers::connect::render(&theme, &view, on_action, on_entry_key)
    }
}

fn entry_error_label(error: &Option<EntryError>, code: bool) -> Option<String> {
    match error {
        Some(EntryError::Rejected { message }) => Some(message.clone()),
        Some(EntryError::Required) => Some(if code {
            "请输入授权码。".to_string()
        } else {
            "请输入 API 密钥。".to_string()
        }),
        None => None,
    }
}

fn authorization_code(authorization: &ProviderAuthorization) -> Option<String> {
    if let Some(index) = authorization.url.find("user_code=") {
        let value = &authorization.url[index + "user_code=".len()..];
        let value = value.split('&').next().unwrap_or(value);

        if !value.is_empty() {
            return Some(value.to_string());
        }
    }

    let instructions = authorization.instructions.trim();

    if instructions.is_empty() {
        return None;
    }

    if let Some((_, tail)) = instructions.rsplit_once(':') {
        let tail = tail.trim();

        if !tail.is_empty() {
            return Some(tail.to_string());
        }
    }

    Some(instructions.to_string())
}

