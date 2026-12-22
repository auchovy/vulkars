// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use gpui::{App, Context, FocusHandle, IntoElement, KeyDownEvent, Render, Window};

use crate::providers::view::connect::{
    ConnectAction, ConnectDialogView, FormControl, FormFieldView, FormOptionView, InputView,
    ScreenView,
};
use theme::Theme;

use crate::runtime::open_in_browser;

use super::model::{field_active, provider_form_defaults};
use super::state::{
    EntryError, ProviderAuthorization, ProviderConnectEffect, ProviderConnectEvent,
    ProviderConnectState, ProviderConnectStatus, start_provider_connect,
    transition_provider_connect,
};
use super::view::{ProviderConnectScreen, ProviderConnectView, select_provider_connect_view};

enum FormInput {
    Text,
    Custom,
}

pub struct ConnectDialog {
    provider_id: String,
    provider_name: String,
    state: ProviderConnectState,
    pending_effects: Vec<ProviderConnectEffect>,
    entry_value: String,
    entry_focus: FocusHandle,
    form_answer: super::model::FormAnswer,
    form_index: Option<usize>,
    form_text: String,
    form_choice: Option<String>,
    form_custom_on: bool,
    form_custom_text: String,
    form_picked: Vec<String>,
    form_opened: bool,
    form_error: Option<String>,
    form_focus: FocusHandle,
}

impl ConnectDialog {
    pub fn new(
        cx: &mut Context<Self>,
        provider_id: impl Into<String>,
        provider_name: impl Into<String>,
    ) -> Self {
        let provider_id = provider_id.into();
        let provider_name = provider_name.into();
        let initial = start_provider_connect();

        Self {
            provider_id,
            provider_name,
            state: initial.state,
            pending_effects: initial.effects,
            entry_value: String::new(),
            entry_focus: cx.focus_handle(),
            form_answer: super::model::FormAnswer::new(),
            form_index: None,
            form_text: String::new(),
            form_choice: None,
            form_custom_on: false,
            form_custom_text: String::new(),
            form_picked: Vec::new(),
            form_opened: false,
            form_error: None,
            form_focus: cx.focus_handle(),
        }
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

    pub fn take_effects(&mut self) -> Vec<ProviderConnectEffect> {
        std::mem::take(&mut self.pending_effects)
    }

    pub fn dispatch(
        &mut self,
        event: ProviderConnectEvent,
        cx: &mut Context<Self>,
    ) -> Vec<ProviderConnectEffect> {
        if let ProviderConnectEvent::IntegrationLoaded { catalog, .. } = &event {
            if let Some(integration) = &catalog.integration {
                if !integration.name.is_empty() {
                    self.provider_name = integration.name.clone();
                }
            }
        }
        let was_form = matches!(self.state, ProviderConnectState::Form { .. });
        let transition = transition_provider_connect(&self.state, event);
        self.state = transition.state;
        let mut effects = transition.effects;
        if !was_form && matches!(self.state, ProviderConnectState::Form { .. }) {
            effects.extend(self.start_form(cx));
        }
        cx.notify();
        effects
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
    fn form_fields(&self) -> Vec<super::model::FormField> {
        self.view()
            .method
            .and_then(|method| method.form)
            .unwrap_or_default()
    }

    fn reset_form_state(&mut self) {
        self.form_answer.clear();
        self.form_index = None;
        self.form_text.clear();
        self.form_choice = None;
        self.form_custom_on = false;
        self.form_custom_text.clear();
        self.form_picked.clear();
        self.form_opened = false;
        self.form_error = None;
    }

    fn start_form(&mut self, cx: &mut Context<Self>) -> Vec<ProviderConnectEffect> {
        self.reset_form_state();
        self.advance_form(super::model::FormAnswer::new(), cx)
    }

    fn advance_form(
        &mut self,
        answer: super::model::FormAnswer,
        cx: &mut Context<Self>,
    ) -> Vec<ProviderConnectEffect> {
        let fields = self.form_fields();
        let mut merged = provider_form_defaults(Some(&fields));
        for (key, value) in &answer {
            merged.insert(key.clone(), value.clone());
        }
        let current = self.form_index;
        let next = fields.iter().enumerate().find(|(index, field)| {
            current.is_none_or(|current| *index > current)
                && (field.kind == super::model::FormFieldKind::External || !field.hidden)
                && field_active(field, &merged)
        });

        let Some((index, field)) = next else {
            self.form_answer = answer.clone();
            return self.dispatch(ProviderConnectEvent::FormSubmitted { answer }, cx);
        };

        self.form_answer = answer;
        self.form_index = Some(index);
        self.form_text.clear();
        self.form_choice = None;
        self.form_custom_on = false;
        self.form_custom_text.clear();
        self.form_picked.clear();
        self.form_opened = false;
        self.form_error = None;

        match field.kind {
            super::model::FormFieldKind::Boolean => {
                if let Some(super::model::FormValue::Bool(value)) = &field.default {
                    self.form_choice = Some(value.to_string());
                }
            }
            super::model::FormFieldKind::Number | super::model::FormFieldKind::Integer => {
                if let Some(super::model::FormValue::Number(value)) = &field.default {
                    self.form_text = value.to_string();
                }
            }
            super::model::FormFieldKind::Multiselect => {
                if let Some(super::model::FormValue::Multiple(values)) = &field.default {
                    self.form_picked = values.clone();
                }
            }
            super::model::FormFieldKind::String => {
                if let Some(super::model::FormValue::Text(value)) = &field.default {
                    if field.options.is_empty() {
                        self.form_text = value.clone();
                    } else if field.options.iter().any(|option| option.value == *value) {
                        self.form_choice = Some(value.clone());
                    } else if field.custom {
                        self.form_custom_on = true;
                        self.form_custom_text = value.clone();
                    }
                }
            }
            super::model::FormFieldKind::External => {}
        }

        cx.notify();
        Vec::new()
    }

    fn multiselect_error(&self, field: &super::model::FormField) -> Option<String> {
        let count = self.form_picked.len();
        if field.required && count == 0 {
            return Some("请至少选择一项。".to_owned());
        }
        if let Some(min) = field.min_items {
            if count < min as usize {
                return Some(format!("至少选择 {min} 项。"));
            }
        }
        if let Some(max) = field.max_items {
            if count > max as usize {
                return Some(format!("最多选择 {max} 项。"));
            }
        }
        None
    }

    fn form_ready(&self) -> bool {
        let Some(index) = self.form_index else {
            return false;
        };
        let fields = self.form_fields();
        let Some(field) = fields.get(index) else {
            return false;
        };
        match field.kind {
            super::model::FormFieldKind::External => self.form_opened,
            super::model::FormFieldKind::Multiselect => self.multiselect_error(field).is_none(),
            super::model::FormFieldKind::Boolean => self.form_choice.is_some(),
            super::model::FormFieldKind::String if !field.options.is_empty() => {
                if self.form_custom_on {
                    !self.form_custom_text.trim().is_empty()
                } else {
                    self.form_choice.is_some()
                }
            }
            _ => true,
        }
    }

    fn confirm_form_value(
        &mut self,
        value: Option<super::model::FormValue>,
        cx: &mut Context<Self>,
    ) -> Vec<ProviderConnectEffect> {
        let Some(index) = self.form_index else {
            return Vec::new();
        };
        let fields = self.form_fields();
        let Some(field) = fields.get(index).cloned() else {
            return Vec::new();
        };
        let required = field.kind != super::model::FormFieldKind::External && field.required;
        if value.is_none() && required {
            self.form_error = Some("此项为必填项。".to_owned());
            cx.notify();
            return Vec::new();
        }
        let mut answer = self.form_answer.clone();
        if let Some(value) = value {
            answer.insert(field.key.clone(), value);
        }
        self.advance_form(answer, cx)
    }

    fn submit_form_field(&mut self, cx: &mut Context<Self>) -> Vec<ProviderConnectEffect> {
        if !self.form_ready() {
            return Vec::new();
        }
        let Some(index) = self.form_index else {
            return Vec::new();
        };
        let fields = self.form_fields();
        let Some(field) = fields.get(index).cloned() else {
            return Vec::new();
        };
        match field.kind {
            super::model::FormFieldKind::External => {
                self.confirm_form_value(Some(super::model::FormValue::Bool(true)), cx)
            }
            super::model::FormFieldKind::Multiselect => {
                let value = if self.form_picked.is_empty() {
                    None
                } else {
                    Some(super::model::FormValue::Multiple(self.form_picked.clone()))
                };
                self.confirm_form_value(value, cx)
            }
            super::model::FormFieldKind::Boolean => {
                let value = self
                    .form_choice
                    .as_deref()
                    .and_then(|choice| match choice {
                        "true" => Some(true),
                        "false" => Some(false),
                        _ => None,
                    })
                    .map(super::model::FormValue::Bool);
                self.confirm_form_value(value, cx)
            }
            super::model::FormFieldKind::String if !field.options.is_empty() => {
                let value = if self.form_custom_on {
                    let text = self.form_custom_text.trim();
                    if text.is_empty() {
                        None
                    } else {
                        Some(super::model::FormValue::Text(text.to_owned()))
                    }
                } else {
                    self.form_choice.clone().map(super::model::FormValue::Text)
                };
                self.confirm_form_value(value, cx)
            }
            super::model::FormFieldKind::String => {
                let text = self.form_text.trim();
                if text.is_empty() {
                    self.confirm_form_value(None, cx)
                } else {
                    self.confirm_form_value(
                        Some(super::model::FormValue::Text(text.to_owned())),
                        cx,
                    )
                }
            }
            super::model::FormFieldKind::Number | super::model::FormFieldKind::Integer => {
                let text = self.form_text.trim();
                if text.is_empty() {
                    return self.confirm_form_value(None, cx);
                }
                match text.parse::<f64>() {
                    Ok(value)
                        if value.is_finite()
                            && (field.kind != super::model::FormFieldKind::Integer
                                || value.fract() == 0.0) =>
                    {
                        self.confirm_form_value(Some(super::model::FormValue::Number(value)), cx)
                    }
                    _ => {
                        self.form_error = Some("请输入有效数字。".to_owned());
                        cx.notify();
                        Vec::new()
                    }
                }
            }
        }
    }

    fn open_form_link(&mut self, cx: &mut Context<Self>) {
        let Some(index) = self.form_index else {
            return;
        };
        let fields = self.form_fields();
        let Some(field) = fields.get(index) else {
            return;
        };
        if field.kind != super::model::FormFieldKind::External {
            return;
        }
        let Some(url) = field.url.as_deref() else {
            return;
        };
        if open_in_browser(url) {
            self.form_opened = true;
            cx.notify();
        }
    }

    fn form_input_target(&self) -> FormInput {
        let Some(index) = self.form_index else {
            return FormInput::Text;
        };
        let fields = self.form_fields();
        let Some(field) = fields.get(index) else {
            return FormInput::Text;
        };
        match field.kind {
            super::model::FormFieldKind::Multiselect if field.custom => FormInput::Custom,
            super::model::FormFieldKind::String
                if !field.options.is_empty() && self.form_custom_on =>
            {
                FormInput::Custom
            }
            _ => FormInput::Text,
        }
    }

    fn handle_action(&mut self, action: ConnectAction, cx: &mut Context<Self>) {
        let effects = match action {
            ConnectAction::Select(index) => self.select(index, cx),
            ConnectAction::Retry => self.retry(cx),
            ConnectAction::SubmitForm => self.submit_form_field(cx),
            ConnectAction::SkipFormField => self.confirm_form_value(None, cx),
            ConnectAction::PickOption(value) => {
                self.form_choice = Some(value);
                self.form_custom_on = false;
                self.form_error = None;
                cx.notify();
                Vec::new()
            }
            ConnectAction::PickCustom => {
                self.form_custom_on = true;
                self.form_choice = None;
                self.form_error = None;
                cx.notify();
                Vec::new()
            }
            ConnectAction::TogglePick(value) => {
                if let Some(position) = self.form_picked.iter().position(|item| item == &value) {
                    self.form_picked.remove(position);
                } else {
                    self.form_picked.push(value);
                }
                self.form_error = None;
                cx.notify();
                Vec::new()
            }
            ConnectAction::AddCustomPick => {
                let value = self.form_custom_text.trim().to_owned();
                if !value.is_empty() && !self.form_picked.contains(&value) {
                    self.form_picked.push(value);
                }
                self.form_custom_text.clear();
                self.form_error = None;
                cx.notify();
                Vec::new()
            }
            ConnectAction::OpenFieldLink => {
                self.open_form_link(cx);
                Vec::new()
            }
            ConnectAction::OpenBrowser => self.open_browser(cx),
            ConnectAction::SubmitEntry => {
                let value = self.entry_value.clone();
                self.submit_entry(value, cx)
            }
            ConnectAction::Back => {
                self.reset_form_state();
                self.back(cx)
            }
            ConnectAction::Close => self.dispose(cx),
        };
        self.pending_effects.extend(effects);
        cx.notify();
    }

    fn on_entry_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        if self.view().submitting {
            return;
        }
        if matches!(self.state, ProviderConnectState::Form { .. }) {
            self.on_form_key(event, cx);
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
            let effects = self.submit_entry(value, cx);
            self.pending_effects.extend(effects);
            return;
        }

        if let Some(ch) = event.keystroke.key_char.as_deref() {
            if !ch.is_empty() && !ch.chars().any(|c| c.is_control()) {
                self.entry_value.push_str(ch);
                cx.notify();
            }
        }
    }

    fn on_form_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let key = event.keystroke.key.to_lowercase();
        if key == "enter" {
            let effects = self.submit_form_field(cx);
            self.pending_effects.extend(effects);
            return;
        }
        let target = self.form_input_target();
        let buffer = match target {
            FormInput::Text => &mut self.form_text,
            FormInput::Custom => &mut self.form_custom_text,
        };
        if key == "backspace" {
            if buffer.pop().is_some() {
                cx.notify();
            }
            return;
        }
        if let Some(ch) = event.keystroke.key_char.as_deref() {
            if !ch.is_empty() && !ch.chars().any(|c| c.is_control()) {
                buffer.push_str(ch);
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
        let code_method_label = view
            .method
            .as_ref()
            .map_or("OAuth", |method| method.label_text());
        let submitting = view.submitting;
        let can_back = view.method_index.is_some()
            && view.status != ProviderConnectStatus::Connected
            && view.screen != ProviderConnectScreen::Methods;

        let form_fields: Vec<super::model::FormField> = view
            .method
            .as_ref()
            .and_then(|method| method.form.clone())
            .unwrap_or_default();
        let form_field = self.form_index.and_then(|index| form_fields.get(index));
        let form_title = form_field
            .map(|field| {
                field.title.clone().unwrap_or_else(|| match field.kind {
                    super::model::FormFieldKind::External => {
                        field.url.clone().unwrap_or_else(|| field.key.clone())
                    }
                    _ => field.key.clone(),
                })
            })
            .unwrap_or_default();
        let form_description = form_field.and_then(|field| field.description.clone());
        let form_error = self.form_error.clone();
        let form_placeholder = form_field
            .and_then(|field| field.placeholder.clone())
            .unwrap_or_default();
        let form_custom_placeholder = if form_placeholder.is_empty() {
            "输入自定义值".to_owned()
        } else {
            form_placeholder.clone()
        };
        let form_owned_options: Vec<(String, String, Option<String>)> =
            match form_field.map(|field| field.kind) {
                Some(super::model::FormFieldKind::Boolean) => {
                    let default_false = form_field.and_then(|field| field.default.as_ref())
                        == Some(&super::model::FormValue::Bool(false));
                    let rows = vec![
                        ("true".to_owned(), "是".to_owned()),
                        ("false".to_owned(), "否".to_owned()),
                    ];
                    let rows: Vec<_> = if default_false {
                        rows.into_iter().rev().collect()
                    } else {
                        rows
                    };
                    rows.into_iter()
                        .map(|(value, label)| (value, label, None))
                        .collect()
                }
                Some(_) => match form_field {
                    Some(field) => {
                        let mut rows: Vec<(String, String, Option<String>)> = field
                            .options
                            .iter()
                            .map(|option| {
                                (
                                    option.value.clone(),
                                    option.label.clone(),
                                    option.description.clone(),
                                )
                            })
                            .collect();
                        if field.kind == super::model::FormFieldKind::Multiselect {
                            for value in &self.form_picked {
                                if !field.options.iter().any(|option| option.value == *value) {
                                    rows.push((value.clone(), value.clone(), None));
                                }
                            }
                        }
                        rows
                    }
                    None => Vec::new(),
                },
                None => Vec::new(),
            };
        let form_options: Vec<FormOptionView<'_>> = form_owned_options
            .iter()
            .map(|(value, label, description)| FormOptionView {
                value: value.as_str(),
                label: label.as_str(),
                description: description.as_deref(),
            })
            .collect();
        let form_field_view = form_field.map(|field| FormFieldView {
            title: form_title.as_str(),
            description: form_description.as_deref(),
            control: match field.kind {
                super::model::FormFieldKind::External => FormControl::External {
                    url: field.url.as_deref().unwrap_or_default(),
                    opened: self.form_opened,
                },
                super::model::FormFieldKind::Boolean => FormControl::Select {
                    options: &form_options,
                    selected: self.form_choice.as_deref(),
                    custom_enabled: false,
                    custom_selected: false,
                    custom_text: "",
                    custom_placeholder: None,
                    focus: &self.form_focus,
                },
                super::model::FormFieldKind::String if !field.options.is_empty() => {
                    FormControl::Select {
                        options: &form_options,
                        selected: self.form_choice.as_deref(),
                        custom_enabled: field.custom,
                        custom_selected: self.form_custom_on,
                        custom_text: &self.form_custom_text,
                        custom_placeholder: Some(form_custom_placeholder.as_str()),
                        focus: &self.form_focus,
                    }
                }
                super::model::FormFieldKind::Multiselect => FormControl::Multiselect {
                    options: &form_options,
                    picked: &self.form_picked,
                    custom: field.custom,
                    custom_text: &self.form_custom_text,
                    focus: &self.form_focus,
                },
                _ => FormControl::Text {
                    value: &self.form_text,
                    placeholder: form_placeholder.as_str(),
                    focus: &self.form_focus,
                },
            },
            error: form_error.as_deref(),
            required: field.required,
            ready: self.form_ready(),
        });

        let screen = match view.screen {
            ProviderConnectScreen::Methods => ScreenView::Methods {
                methods: &method_labels,
            },
            ProviderConnectScreen::EnvironmentOnly => ScreenView::EnvironmentOnly,
            ProviderConnectScreen::Busy => ScreenView::Busy,
            ProviderConnectScreen::Failed => ScreenView::Failed {
                error: view.error.as_deref().unwrap_or_default(),
            },
            ProviderConnectScreen::Form => ScreenView::Form {
                field: form_field_view,
            },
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

        crate::providers::view::connect::render(&theme, &view, on_action, on_entry_key)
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
