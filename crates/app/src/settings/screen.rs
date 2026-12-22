// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 设置屏幕：通用与提供商两个分页的状态与命令分发。
//!
//! 视觉外壳、导航、搜索与分页容器位于 [`crate::settings::view`]；设置页以弹窗叠加在
//! 根视图上，由 `root.rs` 负责开合与关闭后的路由恢复。

use std::collections::HashMap;
use std::ops::Range;

use gpui::{
    AnyElement, App, Bounds, ClickEvent, Context, Entity, EntityInputHandler, FocusHandle,
    IntoElement, KeyDownEvent, Pixels, Render, Stateful, Subscription, UTF16Selection, Window, div,
    prelude::*,
};
use protocol::config::{ConfigEntry, ConfigPatch, ProviderPatch};
use protocol::credential::{CredentialCreateInput, CredentialEntry};
use protocol::id::CredentialId;
use protocol::integration::IntegrationInfo;
use protocol::model::{ModelInfo, ProviderInfo};
use protocol::provider::ProviderModelsInput;
use theme::{Theme, ui_rem};
use ui::widgets::{
    TextInputKey, TextInputState, char_range_to_utf16, handle_text_input_key, utf16_to_char,
    utf16_to_char_range,
};

use crate::navigation::{Navigation, Route, SettingsPage};
use crate::settings::view::sidebar::Section as UiSection;

use super::model::{FontSizeStep, MemorySettings, Settings};
use super::pages;
use super::pages::providers::state::{AccountField, EditorField, ProvidersPage};
use super::search::{
    SettingsSearchCategory, SettingsSearchItem, group_results, rank, settings_search_index,
};
use super::storage;
use super::{from_ui_section, to_ui_section};

/// 设置页发往后端的操作；由根视图取走后经 `runtime::backend` 发送。
#[derive(Clone, Debug)]
pub enum SettingsCommand {
    UpdateConfig(ConfigPatch),
    LoadConfig,
    RefreshProviders,
    CreateCredential {
        attempt: u32,
        input: CredentialCreateInput,
    },
    ActivateCredential {
        attempt: u32,
        id: CredentialId,
    },
    DeleteCredential {
        attempt: u32,
        id: CredentialId,
    },
    UpdateCredential {
        attempt: u32,
        id: CredentialId,
        label: String,
    },
    ProbeProviderModels {
        attempt: u32,
        input: ProviderModelsInput,
    },
    SaveCustomProvider {
        attempt: u32,
        id: String,
        patch: ProviderPatch,
        api_key: String,
    },
    DeleteCustomProvider {
        attempt: u32,
        id: String,
    },
    DisconnectProvider {
        attempt: u32,
        integration_id: String,
    },
    OpenConnect {
        provider_id: String,
        provider_name: String,
    },
}

/// 设置屏幕实体。主 agent 在路由分发处用 [`Screen::new`] 创建并按需渲染。
pub struct Screen {
    navigation: Entity<Navigation>,
    page: SettingsPage,
    settings: Settings,
    memory: MemorySettings,
    query: String,
    search_focus: FocusHandle,
    font_focus: FocusHandle,
    code_font_focus: FocusHandle,
    close_requested: bool,
    models: Vec<ModelInfo>,
    providers: Vec<ProviderInfo>,
    credentials: Vec<CredentialEntry>,
    integrations: Vec<IntegrationInfo>,
    config_entries: Vec<ConfigEntry>,
    commands: Vec<SettingsCommand>,
    error: Option<String>,
    providers_page: ProvidersPage,
    credentials_loaded: bool,
    focus_subscriptions: Vec<Subscription>,
    input_states: HashMap<InputField, TextInputState>,
    dropdown: Option<GeneralDropdown>,
}

/// 通用页当前展开的下拉选择器。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GeneralDropdown {
    UiFontSize,
    FontSize,
    ReduceMotion,
    TranscriptView,
    TimelineWidth,
    CollapseTiming,
    DefaultDestination,
    FollowUpBehavior,
}

/// 设置页可编辑的字体族字段。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum FontTarget {
    Interface,
    Code,
}

/// 设置页中可接收系统输入法文本的聚焦字段。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum InputField {
    Search,
    Font(FontTarget),
    Editor(EditorField),
    Account(AccountField),
    AccountRename,
}

impl Screen {
    /// 按当前路由创建屏幕，并在路由变化时同步分页。
    pub fn new(cx: &mut Context<Self>, navigation: Entity<Navigation>) -> Self {
        let page = match navigation.read(cx).route() {
            Route::Settings { page } => page.unwrap_or(SettingsPage::General),
            _ => SettingsPage::General,
        };

        let screen = Self {
            navigation,
            page,
            settings: storage::load_settings(),
            memory: MemorySettings::default(),
            query: String::new(),
            search_focus: cx.focus_handle(),
            font_focus: cx.focus_handle(),
            code_font_focus: cx.focus_handle(),
            close_requested: false,
            models: Vec::new(),
            providers: Vec::new(),
            credentials: Vec::new(),
            integrations: Vec::new(),
            config_entries: Vec::new(),
            commands: Vec::new(),
            error: None,
            providers_page: ProvidersPage::new(cx),
            credentials_loaded: false,
            focus_subscriptions: Vec::new(),
            input_states: HashMap::new(),
            dropdown: None,
        };

        cx.observe(&screen.navigation, |this, navigation, cx| {
            let route = navigation.read(cx).route().clone();
            this.sync_route(&route, cx);
        })
        .detach();

        screen
    }

    /// 当前设置分页。
    pub fn page(&self) -> SettingsPage {
        self.page
    }

    /// 当前设置快照；主程序可在此读取以写回 `settings.v3`。
    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// 从持久化层灌入设置并刷新界面。
    pub fn set_settings(&mut self, settings: Settings, cx: &mut Context<Self>) {
        self.settings = settings;
        cx.notify();
    }

    /// 从服务端灌入记忆设置并刷新界面。
    pub fn set_memory(&mut self, memory: MemorySettings, cx: &mut Context<Self>) {
        self.memory = memory;
        cx.notify();
    }

    /// 修改本地设置并立即持久化；保存失败时记录错误供页面展示。
    pub(crate) fn edit_settings(&mut self, apply: impl FnOnce(&mut Settings)) {
        apply(&mut self.settings);
        self.error = storage::save_settings(&self.settings).err();
    }

    /// 按档位调整界面字号与正文字号，两者各自在自己的档位上走。
    pub(crate) fn step_font_size(&mut self, step: FontSizeStep) {
        self.edit_settings(|settings| {
            let appearance = &mut settings.appearance;
            appearance.ui_font_size = step.apply(appearance.ui_font_size);
            appearance.font_size = step.apply(appearance.font_size);
        });
    }

    /// 输入时把按键写回指定字体设置并保存。
    pub(crate) fn font_field_key(
        &mut self,
        target: FontTarget,
        event: &KeyDownEvent,
        cx: &App,
    ) -> bool {
        self.apply_input_key(InputField::Font(target), event, cx) != TextInputKey::Ignored
    }

    /// 字体输入框的光标与选区状态。
    pub(crate) fn font_input_state(&self, target: FontTarget) -> TextInputState {
        self.state_for(InputField::Font(target))
    }

    pub(crate) fn font_focus(&self, target: FontTarget) -> &FocusHandle {
        match target {
            FontTarget::Interface => &self.font_focus,
            FontTarget::Code => &self.code_font_focus,
        }
    }

    /// 灌入服务端返回的模型目录。
    pub fn set_models(&mut self, models: Vec<ModelInfo>, cx: &mut Context<Self>) {
        self.models = models;
        cx.notify();
    }

    /// 灌入服务端返回的 provider 目录。
    pub fn set_providers(&mut self, providers: Vec<ProviderInfo>, cx: &mut Context<Self>) {
        self.providers_page_mut().on_catalog_synced(&providers);
        self.providers = providers;
        cx.notify();
    }

    /// provider 目录读取失败。
    pub fn set_providers_failed(&mut self, error: String, cx: &mut Context<Self>) {
        let page = self.providers_page_mut();
        page.loaded = true;
        page.providers_error = Some(error);
        cx.notify();
    }

    /// 灌入服务端返回的凭据列表。
    pub fn set_credentials(&mut self, credentials: Vec<CredentialEntry>, cx: &mut Context<Self>) {
        self.credentials_loaded = true;
        self.credentials = credentials;
        let confirmed = self
            .providers_page()
            .accounts
            .pending_active
            .as_ref()
            .is_some_and(|pending| {
                self.credentials
                    .iter()
                    .any(|entry| entry.id == pending.id && entry.active)
            });
        let page = self.providers_page_mut();
        if let Some(editor) = page.editor.as_mut() {
            editor.existing_key_loading = false;
        }
        if confirmed {
            page.accounts.pending_active = None;
        }
        cx.notify();
    }

    /// 凭据列表读取失败。
    pub fn set_credentials_failed(&mut self, error: String, cx: &mut Context<Self>) {
        let page = self.providers_page_mut();
        page.error = Some(error);
        if let Some(editor) = page.editor.as_mut() {
            editor.existing_key_loading = false;
        }
        cx.notify();
    }

    /// 灌入配置文档列表。
    pub fn set_config_entries(&mut self, entries: Vec<ConfigEntry>, cx: &mut Context<Self>) {
        self.config_entries = entries;
        let page = self.providers_page_mut();
        page.config_loaded = true;
        page.config_error = None;
        cx.notify();
    }

    /// 配置文档读取失败。
    pub fn set_config_failed(&mut self, error: String, cx: &mut Context<Self>) {
        let page = self.providers_page_mut();
        page.config_loaded = true;
        page.config_error = Some(error);
        cx.notify();
    }

    /// 灌入集成列表。
    pub fn set_integrations(&mut self, integrations: Vec<IntegrationInfo>, cx: &mut Context<Self>) {
        self.providers_page_mut()
            .on_integrations_synced(&integrations);
        self.integrations = integrations;
        cx.notify();
    }

    /// 集成列表读取失败。
    pub fn set_integrations_failed(&mut self, error: String, cx: &mut Context<Self>) {
        self.providers_page_mut().error = Some(error);
        cx.notify();
    }

    /// 取走待发送给后端的设置操作。
    pub fn take_commands(&mut self) -> Vec<SettingsCommand> {
        std::mem::take(&mut self.commands)
    }

    pub(crate) fn push_settings_command(&mut self, command: SettingsCommand) {
        self.commands.push(command);
    }

    pub(crate) fn models(&self) -> &[ModelInfo] {
        &self.models
    }

    pub(crate) fn providers(&self) -> &[ProviderInfo] {
        &self.providers
    }

    pub(crate) fn credentials(&self) -> &[CredentialEntry] {
        &self.credentials
    }

    pub(crate) fn integrations(&self) -> &[IntegrationInfo] {
        &self.integrations
    }

    pub(crate) fn config_entries(&self) -> &[ConfigEntry] {
        &self.config_entries
    }

    pub(crate) fn providers_page(&self) -> &ProvidersPage {
        &self.providers_page
    }

    pub(crate) fn providers_page_mut(&mut self) -> &mut ProvidersPage {
        &mut self.providers_page
    }

    pub(crate) fn credentials_loaded(&self) -> bool {
        self.credentials_loaded
    }

    /// 请求根视图打开供应商连接对话框。
    pub(crate) fn open_connect(&mut self, provider_id: &str, provider_name: &str) {
        self.commands.push(SettingsCommand::OpenConnect {
            provider_id: provider_id.to_owned(),
            provider_name: provider_name.to_owned(),
        });
    }

    /// 通用页当前展开的下拉项。
    pub(crate) fn open_dropdown(&self) -> Option<GeneralDropdown> {
        self.dropdown
    }

    /// 切换通用页下拉项：同一项再次触发时收起，否则展开该项。
    pub(crate) fn toggle_dropdown(&mut self, dropdown: GeneralDropdown) {
        self.dropdown = if self.dropdown == Some(dropdown) {
            None
        } else {
            Some(dropdown)
        };
    }

    /// 收起通用页当前展开的下拉项。
    pub(crate) fn close_dropdown(&mut self) {
        self.dropdown = None;
    }

    /// 切换到指定设置分页，并把路由同步为 `Route::Settings { page: Some(page) }`。
    pub fn navigate(&mut self, page: SettingsPage, cx: &mut Context<Self>) {
        self.page = page;
        self.query.clear();
        self.dropdown = None;
        self.navigation.update(cx, |navigation, cx| {
            navigation.navigate(Route::Settings { page: Some(page) }, cx);
        });
        cx.notify();
    }

    /// 弹窗请求关闭；由根视图取走后恢复到打开设置前的路由。
    pub fn take_close_requested(&mut self) -> bool {
        std::mem::take(&mut self.close_requested)
    }

    fn sync_route(&mut self, route: &Route, cx: &mut Context<Self>) {
        let Route::Settings { page } = route else {
            return;
        };
        let next = page.unwrap_or(SettingsPage::General);
        if self.page != next {
            self.page = next;
            self.query.clear();
            self.dropdown = None;
            cx.notify();
        }
    }

    fn apply_focus_requests(&mut self, window: &mut Window, cx: &mut App) {
        let page = self.providers_page_mut();
        let mut focus_editor = false;
        let mut focus_rename = false;
        let mut focus_label = false;
        let mut focus_key = false;
        if let Some(editor) = page.editor.as_mut()
            && editor.focus_pending
        {
            editor.focus_pending = false;
            focus_editor = true;
        }
        if let Some(rename) = page.accounts.renaming.as_mut()
            && rename.need_focus
        {
            rename.need_focus = false;
            focus_rename = true;
        }
        if let Some(form) = page.accounts.adding.as_mut()
            && form.focus_pending
        {
            form.focus_pending = false;
            if form.label.is_empty() {
                focus_label = true;
            } else {
                focus_key = true;
            }
        }
        if focus_editor {
            let handle = page.focus.base_url.clone();
            window.focus(&handle, cx);
        }
        if focus_rename {
            let handle = page.focus.account_rename.clone();
            window.focus(&handle, cx);
        }
        if focus_label {
            let handle = page.focus.account_label.clone();
            window.focus(&handle, cx);
        }
        if focus_key {
            let handle = page.focus.account_key.clone();
            window.focus(&handle, cx);
        }
    }

    fn refresh_focus_listeners(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.focus_subscriptions.clear();
        if self.providers_page().editor.is_some() {
            let handle = self.providers_page().focus.base_url.clone();
            let subscription = cx.on_blur(&handle, window, |screen, _window, cx| {
                screen.on_editor_base_url_blur(cx);
            });
            self.focus_subscriptions.push(subscription);
            let id_handle = self.providers_page().focus.id.clone();
            let id_subscription = cx.on_blur(&id_handle, window, |screen, _window, cx| {
                screen.on_editor_id_blur(cx);
            });
            self.focus_subscriptions.push(id_subscription);
        }
        if self.providers_page().accounts.renaming.is_some() {
            let handle = self.providers_page().focus.account_rename.clone();
            let subscription = cx.on_blur(&handle, window, |screen, _window, cx| {
                screen.submit_account_rename(cx);
            });
            self.focus_subscriptions.push(subscription);
        }
    }

    fn content(&self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        if !self.query.trim().is_empty() {
            return self.search_results(theme, cx);
        }

        let page_view = match self.page {
            SettingsPage::General => pages::general::render(self, theme, cx),
            SettingsPage::Providers => pages::providers::render(self, theme, cx),
        };
        let page_view = match &self.error {
            Some(error) => div()
                .flex()
                .flex_col()
                .gap_4()
                .child(
                    div()
                        .text_size(ui_rem(13.))
                        .text_color(theme.colors.danger)
                        .child(format!("设置保存失败：{error}")),
                )
                .child(page_view)
                .into_any_element(),
            None => page_view,
        };

        crate::settings::view::search::render_content_scroll(page_view).into_any_element()
    }

    fn search_results(&self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let index = settings_search_index();
        let ranked = rank(&self.query, &index);
        let shown = group_results(&ranked);

        let mut children: Vec<AnyElement> = Vec::new();
        if shown.is_empty() {
            children.push(
                ui::widgets::empty_state(
                    theme,
                    "没有匹配的设置项",
                    "换一个关键词，或从左侧导航进入具体分页。",
                )
                .into_any_element(),
            );
        } else {
            let mut category: Option<SettingsSearchCategory> = None;
            for item in &shown {
                let current = item.category();
                if category != Some(current) {
                    category = Some(current);
                    children.push(
                        crate::settings::view::search::render_group_label(theme, current.label())
                            .into_any_element(),
                    );
                }
                children.push(result_row(theme, item, cx).into_any_element());
            }
        }

        crate::settings::view::search::render_results_scroll(children).into_any_element()
    }
}

impl Render for Screen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::from_appearance(window.appearance());
        self.apply_focus_requests(window, cx);
        self.refresh_focus_listeners(window, cx);
        let section = to_ui_section(self.page);
        let search_entity = cx.entity();
        let search_weak = search_entity.downgrade();
        let search_state = self.state_for(InputField::Search);
        let search = crate::settings::view::search::SearchField {
            id: "settings-search",
            query: &self.query,
            placeholder: "搜索设置",
            focus: &self.search_focus,
            state: &search_state,
            entity: search_entity,
        };
        let on_search_key = move |event: &KeyDownEvent, _: &mut Window, cx: &mut App| {
            search_weak
                .update(cx, |screen, cx| {
                    let handled = screen.search_input_key(event, cx) != TextInputKey::Ignored;
                    if handled {
                        cx.notify();
                    }
                    handled
                })
                .unwrap_or(false)
        };
        let entity = cx.weak_entity();
        let on_select = move |section: UiSection, _window: &mut Window, cx: &mut App| {
            let page = from_ui_section(section);
            let _ = entity.update(cx, |screen, cx| screen.navigate(page, cx));
        };
        let weak = cx.weak_entity();
        let on_close = move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
            let _ = weak.update(cx, |screen, cx| {
                screen.close_requested = true;
                cx.notify();
            });
        };
        let content = self.content(&theme, cx);
        let dialog = crate::settings::view::dialog::render(
            &theme,
            section,
            &search,
            content,
            on_select,
            on_search_key,
            on_close,
        );
        let mut root = div().absolute().inset_0().child(dialog);
        if self.providers_page().delete_dialog.is_some() {
            root = root.child(pages::providers::render_delete_dialog(self, &theme, cx));
        } else if self
            .providers_page()
            .editor
            .as_ref()
            .is_some_and(|editor| editor.discard_confirm)
        {
            root = root.child(pages::providers::render_discard_dialog(self, &theme, cx));
        } else if self.providers_page().picker_open {
            root = root.child(pages::providers::render_picker(self, &theme, cx));
        } else if self.providers_page().editor.is_some() {
            root = root.child(pages::providers::render_editor(self, &theme, cx));
        }
        root
    }
}

impl Screen {
    fn focused_input(&self, window: &Window) -> Option<InputField> {
        let focus = &self.providers_page.focus;
        if self.search_focus.is_focused(window) {
            Some(InputField::Search)
        } else if self.font_focus.is_focused(window) {
            Some(InputField::Font(FontTarget::Interface))
        } else if self.code_font_focus.is_focused(window) {
            Some(InputField::Font(FontTarget::Code))
        } else if focus.name.is_focused(window) {
            Some(InputField::Editor(EditorField::Name))
        } else if focus.id.is_focused(window) {
            Some(InputField::Editor(EditorField::Id))
        } else if focus.base_url.is_focused(window) {
            Some(InputField::Editor(EditorField::BaseUrl))
        } else if focus.api_key.is_focused(window) {
            Some(InputField::Editor(EditorField::ApiKey))
        } else if focus.model_search.is_focused(window) {
            Some(InputField::Editor(EditorField::ModelSearch))
        } else if focus.manual_model.is_focused(window) {
            Some(InputField::Editor(EditorField::ManualModel))
        } else if focus.account_label.is_focused(window) {
            Some(InputField::Account(AccountField::Label))
        } else if focus.account_key.is_focused(window) {
            Some(InputField::Account(AccountField::Key))
        } else if focus.account_rename.is_focused(window) {
            Some(InputField::AccountRename)
        } else {
            None
        }
    }

    fn input_focus(&self, field: InputField) -> &FocusHandle {
        let focus = &self.providers_page.focus;
        match field {
            InputField::Search => &self.search_focus,
            InputField::Font(target) => match target {
                FontTarget::Interface => &self.font_focus,
                FontTarget::Code => &self.code_font_focus,
            },
            InputField::Editor(field) => match field {
                EditorField::Name => &focus.name,
                EditorField::Id => &focus.id,
                EditorField::BaseUrl => &focus.base_url,
                EditorField::ApiKey => &focus.api_key,
                EditorField::ModelSearch => &focus.model_search,
                EditorField::ManualModel => &focus.manual_model,
            },
            InputField::Account(field) => match field {
                AccountField::Label => &focus.account_label,
                AccountField::Key => &focus.account_key,
            },
            InputField::AccountRename => &focus.account_rename,
        }
    }

    fn input_text(&self, field: InputField) -> Option<&str> {
        match field {
            InputField::Search => Some(self.query.as_str()),
            InputField::Font(target) => Some(match target {
                FontTarget::Interface => self.settings.appearance.sans.as_str(),
                FontTarget::Code => self.settings.appearance.mono.as_str(),
            }),
            InputField::Editor(field) => {
                let editor = self.providers_page.editor.as_ref()?;
                Some(match field {
                    EditorField::Name => &editor.draft.name,
                    EditorField::Id => &editor.draft.id,
                    EditorField::BaseUrl => &editor.draft.base_url,
                    EditorField::ApiKey => &editor.draft.api_key,
                    EditorField::ModelSearch => &editor.model_query,
                    EditorField::ManualModel => &editor.manual_model,
                })
            }
            InputField::Account(field) => {
                let form = self.providers_page.accounts.adding.as_ref()?;
                Some(match field {
                    AccountField::Label => &form.label,
                    AccountField::Key => &form.key,
                })
            }
            InputField::AccountRename => {
                let rename = self.providers_page.accounts.renaming.as_ref()?;
                Some(rename.draft.as_str())
            }
        }
    }

    fn state_for(&self, field: InputField) -> TextInputState {
        let char_count = self
            .input_text(field)
            .map_or(0, |text| text.chars().count());
        self.input_states
            .get(&field)
            .cloned()
            .unwrap_or_else(|| TextInputState::at_end(char_count))
            .clamped(char_count)
    }

    fn store_state(&mut self, field: InputField, state: TextInputState) {
        let char_count = self
            .input_text(field)
            .map_or(0, |text| text.chars().count());
        self.input_states.insert(field, state.clamped(char_count));
    }

    /// 用统一步进逻辑处理字段按键，并把文本变化交给字段语义入口。
    fn apply_input_key(
        &mut self,
        field: InputField,
        event: &KeyDownEvent,
        cx: &App,
    ) -> TextInputKey {
        let Some(before) = self.input_text(field).map(str::to_owned) else {
            return TextInputKey::Ignored;
        };
        let mut updated = before;
        let mut state = self.state_for(field);
        let result = handle_text_input_key(&mut updated, &mut state, event, cx);
        if result == TextInputKey::Ignored {
            return result;
        }
        if result == TextInputKey::Edited {
            self.replace_input_text(field, updated);
        }
        self.store_state(field, state);
        result
    }

    pub(crate) fn search_input_key(&mut self, event: &KeyDownEvent, cx: &App) -> TextInputKey {
        if event.keystroke.key.eq_ignore_ascii_case("escape") {
            if self.query.is_empty() {
                return TextInputKey::Ignored;
            }
            self.query.clear();
            self.input_states
                .insert(InputField::Search, TextInputState::at_end(0));
            return TextInputKey::Edited;
        }
        self.apply_input_key(InputField::Search, event, cx)
    }

    pub(crate) fn editor_input_state(&self, field: EditorField) -> TextInputState {
        self.state_for(InputField::Editor(field))
    }

    pub(crate) fn editor_input_key(
        &mut self,
        field: EditorField,
        event: &KeyDownEvent,
        cx: &App,
    ) -> TextInputKey {
        self.apply_input_key(InputField::Editor(field), event, cx)
    }

    pub(crate) fn account_input_state(&self, field: AccountField) -> TextInputState {
        self.state_for(InputField::Account(field))
    }

    pub(crate) fn account_input_key(
        &mut self,
        field: AccountField,
        event: &KeyDownEvent,
        cx: &App,
    ) -> TextInputKey {
        self.apply_input_key(InputField::Account(field), event, cx)
    }

    pub(crate) fn account_rename_input_state(&self) -> TextInputState {
        self.state_for(InputField::AccountRename)
    }

    pub(crate) fn account_rename_input_key(
        &mut self,
        event: &KeyDownEvent,
        cx: &App,
    ) -> TextInputKey {
        self.apply_input_key(InputField::AccountRename, event, cx)
    }

    fn replace_input_text(&mut self, field: InputField, updated: String) -> bool {
        match field {
            InputField::Search => {
                if self.query == updated {
                    false
                } else {
                    self.query = updated;
                    true
                }
            }
            InputField::Font(target) => {
                let current = match target {
                    FontTarget::Interface => &self.settings.appearance.sans,
                    FontTarget::Code => &self.settings.appearance.mono,
                };
                if *current == updated {
                    return false;
                }
                self.edit_settings(|settings| {
                    let slot = match target {
                        FontTarget::Interface => &mut settings.appearance.sans,
                        FontTarget::Code => &mut settings.appearance.mono,
                    };
                    *slot = updated;
                });
                true
            }
            InputField::Editor(field) => self.replace_editor_field_text(field, updated),
            InputField::Account(field) => self.replace_account_field_text(field, updated),
            InputField::AccountRename => self.replace_account_rename_text(updated),
        }
    }

    fn apply_input_replacement(
        &mut self,
        field: InputField,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        new_selected_range_utf16: Option<Range<usize>>,
        mark: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(text) = self.input_text(field).map(str::to_owned) else {
            return;
        };
        let mut state = self.state_for(field);
        let total = text.chars().count();
        let marked_range = state
            .marked_range()
            .map(|range| char_range_to_utf16(&text, &range));
        let fallback = state.selection_range().unwrap_or_else(|| {
            let cursor = state.cursor().min(total);
            cursor..cursor
        });
        let range = match range_utf16.or(marked_range) {
            Some(range_utf16) => utf16_to_char_range(&text, &range_utf16),
            None => fallback,
        };
        let start = range.start.min(total);
        let end = range.end.min(total).max(start);
        let mut updated = text;
        state.replace_range(&mut updated, start, end, new_text);
        let inserted = state.cursor().saturating_sub(start);
        if mark {
            state.set_marked(Some(start..start + inserted));
        }
        if let Some(selected) = new_selected_range_utf16 {
            let inserted_text: String = updated.chars().skip(start).take(inserted).collect();
            let sel_start = start + utf16_to_char(&inserted_text, selected.start);
            let sel_end = start + utf16_to_char(&inserted_text, selected.end);
            state.set_selection(sel_start.min(sel_end), sel_start.max(sel_end));
        }
        self.replace_input_text(field, updated);
        self.store_state(field, state);
        let focus = self.input_focus(field).clone();
        window.notify_text_input_changed(&focus);
        window.notify_text_selection_changed(&focus);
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
        let field = self.focused_input(window)?;
        let text = self.input_text(field)?;
        let range = utf16_to_char_range(text, &range_utf16);
        actual_range.replace(char_range_to_utf16(text, &range));
        Some(
            text.chars()
                .skip(range.start)
                .take(range.end.saturating_sub(range.start))
                .collect(),
        )
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let field = self.focused_input(window)?;
        let text = self.input_text(field)?;
        let state = self.state_for(field);
        let cursor = state.cursor();
        let range = state.selection_range().unwrap_or(cursor..cursor);
        Some(UTF16Selection {
            range: char_range_to_utf16(text, &range),
            reversed: state.selection_reversed(),
        })
    }

    fn marked_text_range(
        &self,
        window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Range<usize>> {
        let field = self.focused_input(window)?;
        let text = self.input_text(field)?;
        let state = self.state_for(field);
        let range = state.marked_range()?;
        let range = char_range_to_utf16(text, &range);
        (!range.is_empty()).then_some(range)
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(field) = self.focused_input(window) else {
            return;
        };
        let had_mark = self
            .input_states
            .get(&field)
            .and_then(TextInputState::marked_range)
            .is_some();
        if had_mark && let Some(state) = self.input_states.get_mut(&field) {
            state.unmark();
        }
        let focus = self.input_focus(field).clone();
        window.notify_text_input_changed(&focus);
        if had_mark {
            window.notify_text_selection_changed(&focus);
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
        let Some(field) = self.focused_input(window) else {
            return;
        };
        self.apply_input_replacement(field, range_utf16, new_text, None, false, window, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        new_selected_range: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(field) = self.focused_input(window) else {
            return;
        };
        self.apply_input_replacement(
            field,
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
        let Some(field) = self.focused_input(window) else {
            return;
        };
        let Some(text) = self.input_text(field).map(str::to_owned) else {
            return;
        };
        let range = utf16_to_char_range(&text, &range_utf16);
        let mut state = self.state_for(field);
        state.set_selection(range.start, range.end);
        self.store_state(field, state);
        let focus = self.input_focus(field).clone();
        window.notify_text_selection_changed(&focus);
        cx.notify();
    }

    fn text_length_utf16(&mut self, window: &mut Window, _cx: &mut Context<Self>) -> Option<usize> {
        let field = self.focused_input(window)?;
        let text = self.input_text(field)?;
        Some(text.encode_utf16().count())
    }
}

fn result_row(
    theme: &Theme,
    item: &SettingsSearchItem,
    cx: &mut Context<Screen>,
) -> Stateful<gpui::Div> {
    let page = item.page;
    let entity = cx.weak_entity();
    let view = crate::settings::view::search::SearchResultView {
        id: &item.id,
        title: &item.title,
        description: &item.description,
        page_name: &item.page_name,
        owner: &item.owner,
    };
    crate::settings::view::search::render_result_row(theme, &view, move |_, _, cx| {
        let _ = entity.update(cx, |screen, cx| screen.navigate(page, cx));
    })
}
