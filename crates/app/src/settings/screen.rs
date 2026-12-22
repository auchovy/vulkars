// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 设置屏幕：提供商与模型两个分页的状态与命令分发。
//!
//! 视觉外壳、导航、搜索与分页容器位于 [`crate::settings::view`]；设置页以弹窗叠加在
//! 根视图上，由 `root.rs` 负责开合与关闭后的路由恢复。

use std::collections::BTreeSet;

use gpui::{
    AnyElement, App, ClickEvent, Context, Entity, FocusHandle, IntoElement, KeyDownEvent, Render,
    Stateful, Subscription, Window, div, prelude::*,
};
use protocol::config::{ConfigEntry, ConfigPatch, ProviderPatch};
use protocol::credential::{CredentialCreateInput, CredentialEntry};
use protocol::id::CredentialId;
use protocol::integration::IntegrationInfo;
use protocol::model::{ModelInfo, ModelSelection, ProviderInfo};
use protocol::provider::ProviderModelsInput;
use theme::Theme;

use crate::navigation::{Navigation, Route, SettingsPage};
use crate::settings::view::sidebar::Section as UiSection;

use super::model::{MemorySettings, Settings};
use super::pages;
use super::pages::providers::state::{self, ProvidersPage};
use super::search::{
    SettingsSearchCategory, SettingsSearchItem, group_results, rank, settings_search_index,
};
use super::storage::{self, ModelState};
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
    close_requested: bool,
    models: Vec<ModelInfo>,
    default_model: Option<ModelInfo>,
    providers: Vec<ProviderInfo>,
    credentials: Vec<CredentialEntry>,
    integrations: Vec<IntegrationInfo>,
    config_entries: Vec<ConfigEntry>,
    model_state: ModelState,
    commands: Vec<SettingsCommand>,
    error: Option<String>,
    providers_page: ProvidersPage,
    credentials_loaded: bool,
    focus_subscriptions: Vec<Subscription>,
}

impl Screen {
    /// 按当前路由创建屏幕，并在路由变化时同步分页。
    pub fn new(cx: &mut Context<Self>, navigation: Entity<Navigation>) -> Self {
        let page = match navigation.read(cx).route() {
            Route::Settings { page } => page.unwrap_or(SettingsPage::Providers),
            _ => SettingsPage::Providers,
        };

        let screen = Self {
            navigation,
            page,
            settings: storage::load_settings(),
            memory: MemorySettings::default(),
            query: String::new(),
            search_focus: cx.focus_handle(),
            close_requested: false,
            models: Vec::new(),
            default_model: None,
            providers: Vec::new(),
            credentials: Vec::new(),
            integrations: Vec::new(),
            config_entries: Vec::new(),
            model_state: storage::load_model_state(),
            commands: Vec::new(),
            error: None,
            providers_page: ProvidersPage::new(cx),
            credentials_loaded: false,
            focus_subscriptions: Vec::new(),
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

    /// 灌入服务端返回的模型目录与默认模型。
    pub fn set_models(
        &mut self,
        models: Vec<ModelInfo>,
        default: Option<ModelInfo>,
        cx: &mut Context<Self>,
    ) {
        self.models = models;
        self.default_model = default;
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

    pub(crate) fn default_model(&self) -> Option<&ModelInfo> {
        self.default_model.as_ref()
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

    pub(crate) fn is_model_visible(&self, provider_id: &str, model_id: &str) -> bool {
        self.model_state.visible(provider_id, model_id)
    }

    pub(crate) fn toggle_model_visible(&mut self, provider_id: &str, model_id: &str) {
        let visible = !self.model_state.visible(provider_id, model_id);
        self.model_state.set_visible(provider_id, model_id, visible);
        self.persist_model_state();
    }

    pub(crate) fn set_all_models_visible(&mut self, visible: bool) {
        let keys: Vec<(String, String)> = self
            .models
            .iter()
            .map(|model| (model.provider_id.to_string(), model.id.clone()))
            .collect();
        self.model_state.set_all_visible(&keys, visible);
        self.persist_model_state();
    }

    /// 选择默认模型：写入配置文档，并确保它不再被模型可见性隐藏。
    pub(crate) fn set_default_model(&mut self, provider_id: &str, model_id: &str) {
        self.model_state.set_visible(provider_id, model_id, true);
        self.persist_model_state();
        self.commands
            .push(SettingsCommand::UpdateConfig(ConfigPatch {
                model: Some(Some(ModelSelection::new(provider_id, model_id))),
                ..ConfigPatch::default()
            }));
    }

    /// 请求根视图打开供应商连接对话框。
    pub(crate) fn open_connect(&mut self, provider_id: &str, provider_name: &str) {
        self.commands.push(SettingsCommand::OpenConnect {
            provider_id: provider_id.to_owned(),
            provider_name: provider_name.to_owned(),
        });
    }

    fn persist_model_state(&mut self) {
        self.error = storage::save_model_state(&self.model_state).err();
    }

    /// 切换到指定设置分页，并把路由同步为 `Route::Settings { page: Some(page) }`。
    pub fn navigate(&mut self, page: SettingsPage, cx: &mut Context<Self>) {
        self.page = page;
        self.query.clear();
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
        let next = page.unwrap_or(SettingsPage::Providers);
        if self.page != next {
            self.page = next;
            self.query.clear();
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
            SettingsPage::Providers => pages::providers::render(self, theme, cx),
            SettingsPage::Models => pages::models::render(self, theme, cx),
        };
        let page_view = match &self.error {
            Some(error) => div()
                .flex()
                .flex_col()
                .gap_4()
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(theme.colors.danger)
                        .child(format!("设置保存失败：{error}")),
                )
                .child(page_view)
                .into_any_element(),
            None => page_view,
        };

        crate::settings::view::search::render_content_scroll(theme, page_view).into_any_element()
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

        crate::settings::view::search::render_results_scroll(theme, children).into_any_element()
    }
}

impl Render for Screen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::from_appearance(window.appearance());
        self.apply_focus_requests(window, cx);
        self.refresh_focus_listeners(window, cx);
        let section = to_ui_section(self.page);
        let search = crate::settings::view::search::SearchField {
            id: "settings-search",
            query: &self.query,
            placeholder: "搜索设置",
            focus: &self.search_focus,
        };
        let on_search_key = cx.listener(|screen, event: &KeyDownEvent, _, cx| {
            if crate::settings::view::input::apply_search_edit(&mut screen.query, event) {
                cx.notify();
            }
        });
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
        let mut provider_ids: BTreeSet<String> = self
            .providers
            .iter()
            .map(|provider| provider.id.to_string())
            .collect();
        provider_ids.extend(state::custom_ids(self));
        let provider_count = provider_ids.len();
        let model_count = self.models.len();
        let content = self.content(&theme, cx);
        let dialog = crate::settings::view::dialog::render(
            &theme,
            section,
            &search,
            provider_count,
            model_count,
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
        } else if self.providers_page().editor.is_some() {
            root = root.child(pages::providers::render_editor(self, &theme, cx));
        }
        root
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
