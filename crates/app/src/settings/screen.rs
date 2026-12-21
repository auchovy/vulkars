// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 设置屏幕：左侧导航、顶部搜索与右侧分页（对应
//! `packages/app/src/settings/shell.tsx`、`navigation.tsx`、`search.tsx`）。
//!
//! 屏幕在内存中保存一份 [`Settings`] 与 [`MemorySettings`]，主 agent
//! 通过 [`Screen::set_settings`] / [`Screen::set_memory`] 从持久化层灌入，
//! 并读取 [`Screen::settings`] / [`Screen::memory`] 写回。
//!
//! 视觉外壳、导航、搜索与分页容器位于 [`ui::settings`]；设置页以弹窗叠加在
//! 根视图上，由 `root.rs` 负责开合与关闭后的路由恢复。

use gpui::{
    AnyElement, App, ClickEvent, Context, Entity, FocusHandle, IntoElement, KeyDownEvent, Render,
    Stateful, Window, div, prelude::*,
};
use protocol::config::{ConfigPatch, MemoryAutoInject, MemoryConfig};
use protocol::credential::{CredentialCreateInput, CredentialEntry, CredentialValue};
use protocol::id::CredentialId;
use protocol::model::{ModelInfo, ModelSelection, ProviderInfo};
use ui::settings::sidebar::Section as UiSection;
use ui::theme::Theme;

use crate::navigation::{Navigation, Route, SettingsPage};

use super::model::{MemoryInjectionMode, MemorySettings, Settings};
use super::pages;
use super::storage::{self, ModelState};
use super::{from_ui_section, to_ui_section};
use super::search::{
    SettingsSearchCategory, SettingsSearchInput, SettingsSearchItem, SettingsSearchProject,
    SettingsSearchServer, group_results, rank, settings_search_index,
};

/// 设置页发往后端的操作；由根视图取走后经 `runtime::backend` 发送。
#[derive(Clone, Debug)]
pub enum SettingsCommand {
    UpdateConfig(ConfigPatch),
    CreateCredential(CredentialCreateInput),
    ActivateCredential(CredentialId),
    DeleteCredential(CredentialId),
}

/// 配色方案偏好；实际主题仍由窗口外观决定，接入后由主程序落地。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ColorScheme {
    Light,
    Dark,
    #[default]
    System,
}

/// 设置屏幕实体。主 agent 在路由分发处用 [`Screen::new`] 创建并按需渲染。
pub struct Screen {
    navigation: Entity<Navigation>,
    page: SettingsPage,
    settings: Settings,
    memory: MemorySettings,
    query: String,
    search_focus: FocusHandle,
    keybind_query: String,
    keybind_focus: FocusHandle,
    close_requested: bool,
    pub(crate) color_scheme: ColorScheme,
    pub(crate) zoom_percent: f64,
    pub(crate) pinch_zoom: bool,
    pub(crate) spellcheck: bool,
    pub(crate) sound_preview: Option<String>,
    models: Vec<ModelInfo>,
    default_model: Option<ModelInfo>,
    providers: Vec<ProviderInfo>,
    credentials: Vec<CredentialEntry>,
    model_state: ModelState,
    commands: Vec<SettingsCommand>,
    error: Option<String>,
    connect_provider: Option<String>,
    connect_input: String,
    connect_focus: FocusHandle,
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
            keybind_query: String::new(),
            keybind_focus: cx.focus_handle(),
            close_requested: false,
            color_scheme: ColorScheme::System,
            zoom_percent: 100.,
            pinch_zoom: true,
            spellcheck: true,
            sound_preview: None,
            models: Vec::new(),
            default_model: None,
            providers: Vec::new(),
            credentials: Vec::new(),
            model_state: storage::load_model_state(),
            commands: Vec::new(),
            error: None,
            connect_provider: None,
            connect_input: String::new(),
            connect_focus: cx.focus_handle(),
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

    /// 当前记忆设置快照（服务端全局配置）。
    pub fn memory(&self) -> &MemorySettings {
        &self.memory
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
        self.providers = providers;
        cx.notify();
    }

    /// 灌入服务端返回的凭据列表。
    pub fn set_credentials(&mut self, credentials: Vec<CredentialEntry>, cx: &mut Context<Self>) {
        self.credentials = credentials;
        cx.notify();
    }

    /// 取走待发送给后端的设置操作。
    pub fn take_commands(&mut self) -> Vec<SettingsCommand> {
        std::mem::take(&mut self.commands)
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
        self.commands.push(SettingsCommand::UpdateConfig(ConfigPatch {
            model: Some(Some(ModelSelection::new(provider_id, model_id))),
            ..ConfigPatch::default()
        }));
    }

    pub(crate) fn connect_provider(&self) -> Option<&str> {
        self.connect_provider.as_deref()
    }

    pub(crate) fn connect_input(&self) -> &str {
        &self.connect_input
    }

    pub(crate) fn connect_focus(&self) -> &FocusHandle {
        &self.connect_focus
    }

    pub(crate) fn begin_connect(&mut self, provider_id: &str) {
        self.connect_provider = Some(provider_id.to_owned());
        self.connect_input.clear();
    }

    pub(crate) fn cancel_connect(&mut self) {
        self.connect_provider = None;
        self.connect_input.clear();
    }

    /// 提交 API 密钥：创建并激活对应凭据。
    pub(crate) fn submit_connect(&mut self) {
        let Some(provider_id) = self.connect_provider.clone() else {
            return;
        };
        let key = self.connect_input.trim().to_owned();
        if key.is_empty() {
            return;
        }
        let integration_id = self
            .providers
            .iter()
            .find(|provider| provider.id.as_str() == provider_id)
            .map(|provider| {
                provider
                    .integration_id
                    .clone()
                    .unwrap_or_else(|| provider.id.to_string())
            })
            .unwrap_or(provider_id);
        self.commands
            .push(SettingsCommand::CreateCredential(CredentialCreateInput {
                id: None,
                integration_id,
                label: Some("API 密钥".to_owned()),
                value: CredentialValue::Key {
                    key,
                    metadata: None,
                },
                activate: Some(true),
            }));
        self.connect_provider = None;
        self.connect_input.clear();
    }

    pub(crate) fn on_connect_key(&mut self, event: &KeyDownEvent) -> bool {
        let key = event.keystroke.key.to_lowercase();
        if key == "backspace" {
            return self.connect_input.pop().is_some();
        }
        if key == "escape" {
            if self.connect_provider.is_none() && self.connect_input.is_empty() {
                return false;
            }
            self.cancel_connect();
            return true;
        }
        if key == "enter" {
            self.submit_connect();
            return true;
        }
        if let Some(ch) = event.keystroke.key_char.as_deref() {
            if !ch.is_empty() && !ch.chars().any(|c| c.is_control()) {
                self.connect_input.push_str(ch);
                return true;
            }
        }
        false
    }

    pub(crate) fn activate_credential(&mut self, id: CredentialId) {
        self.commands
            .push(SettingsCommand::ActivateCredential(id));
    }

    pub(crate) fn delete_credential(&mut self, id: CredentialId) {
        self.commands.push(SettingsCommand::DeleteCredential(id));
    }

    /// 断开提供商：删除该集成下已保存的全部凭据。
    pub(crate) fn disconnect_provider(&mut self, integration_id: &str) {
        let ids: Vec<CredentialId> = self
            .credentials
            .iter()
            .filter(|entry| entry.integration_id == integration_id)
            .map(|entry| entry.id.clone())
            .collect();
        for id in ids {
            self.commands.push(SettingsCommand::DeleteCredential(id));
        }
    }

    fn persist_model_state(&mut self) {
        self.error = storage::save_model_state(&self.model_state).err();
    }

    /// 切换到指定设置分页，并把路由同步为 `Route::Settings { page: Some(page) }`。
    pub fn navigate(&mut self, page: SettingsPage, cx: &mut Context<Self>) {
        self.page = page;
        self.query.clear();
        self.keybind_query.clear();
        self.navigation.update(cx, |navigation, cx| {
            navigation.navigate(Route::Settings { page: Some(page) }, cx);
        });
        cx.notify();
    }

    /// 弹窗请求关闭；由根视图取走后恢复到打开设置前的路由。
    pub fn take_close_requested(&mut self) -> bool {
        std::mem::take(&mut self.close_requested)
    }

    pub(crate) fn edit_settings(&mut self, apply: impl FnOnce(&mut Settings)) {
        apply(&mut self.settings);
        self.error = storage::save_settings(&self.settings).err();
    }

    /// 修改记忆设置并排队写回后端配置。
    pub(crate) fn edit_memory(&mut self, apply: impl FnOnce(&mut MemorySettings)) {
        apply(&mut self.memory);
        self.commands
            .push(SettingsCommand::UpdateConfig(memory_patch(self.memory)));
    }

    pub(crate) fn keybind_query(&self) -> &str {
        &self.keybind_query
    }

    fn sync_route(&mut self, route: &Route, cx: &mut Context<Self>) {
        let Route::Settings { page } = route else {
            return;
        };
        let next = page.unwrap_or(SettingsPage::General);
        if self.page != next {
            self.page = next;
            self.query.clear();
            self.keybind_query.clear();
            cx.notify();
        }
    }

    pub(crate) fn keybind_search(&self, theme: &Theme, cx: &mut Context<Self>) -> Stateful<gpui::Div> {
        let view = ui::settings::search::SearchField {
            id: "settings-keybind-search",
            query: &self.keybind_query,
            placeholder: "搜索快捷键",
            focus: &self.keybind_focus,
        };
        let on_key = cx.listener(|screen, event: &KeyDownEvent, _, cx| {
            if apply_key_edit(&mut screen.keybind_query, event) {
                cx.notify();
            }
        });
        ui::settings::search::render_search_field(theme, &view, on_key)
    }

    fn content(&self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        if !self.query.trim().is_empty() {
            return self.search_results(theme, cx);
        }

        let page_view = match self.page {
            SettingsPage::General => pages::general::render(self, theme, cx),
            SettingsPage::Appearance => pages::appearance::render(self, theme, cx),
            SettingsPage::Keybinds => pages::keybinds::render(self, theme, cx),
            SettingsPage::Permissions => pages::permissions::render(self, theme, cx),
            SettingsPage::Workspaces => pages::workspaces::render(self, theme, cx),
            SettingsPage::Experimental => pages::experimental::render(self, theme, cx),
            SettingsPage::Notifications => pages::notifications::render(self, theme, cx),
            SettingsPage::Memory => pages::memory::render(self, theme, cx),
            SettingsPage::Models => pages::models::render(self, theme, cx),
            SettingsPage::Providers => pages::providers::render(self, theme, cx),
            SettingsPage::Servers => pages::servers::render(self, theme, cx),
            SettingsPage::Trash => pages::trash::render(self, theme, cx),
            SettingsPage::About => pages::about::render(self, theme, cx),
        };
        let page_view = match &self.error {
            Some(error) => div()
                .flex()
                .flex_col()
                .gap_4()
                .child(ui::settings::note(theme, format!("设置保存失败：{error}")))
                .child(page_view)
                .into_any_element(),
            None => page_view,
        };

        ui::settings::search::render_content_scroll(theme, page_view).into_any_element()
    }

    fn search_results(&self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let servers = search_servers();
        let index = settings_search_index(&SettingsSearchInput {
            servers: &servers,
            selected: Some("local"),
            desktop: true,
            mobile: false,
        });
        let ranked = rank(&self.query, &index);
        let shown = group_results(&ranked);

        let mut children: Vec<AnyElement> = Vec::new();
        if shown.is_empty() {
            children.push(
                pages::empty_state(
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
                        ui::settings::search::render_group_label(theme, current.label())
                            .into_any_element(),
                    );
                }
                children.push(result_row(theme, item, cx).into_any_element());
            }
        }

        ui::settings::search::render_results_scroll(theme, children).into_any_element()
    }
}

impl Render for Screen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::from_appearance(window.appearance());
        let section = to_ui_section(self.page);
        let search = ui::settings::search::SearchField {
            id: "settings-search",
            query: &self.query,
            placeholder: "搜索设置",
            focus: &self.search_focus,
        };
        let on_search_key = cx.listener(|screen, event: &KeyDownEvent, _, cx| {
            if apply_key_edit(&mut screen.query, event) {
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
        let content = self.content(&theme, cx);
        ui::settings::dialog::render(
            &theme,
            section,
            &search,
            content,
            on_select,
            on_search_key,
            on_close,
        )
    }
}

fn result_row(theme: &Theme, item: &SettingsSearchItem, cx: &mut Context<Screen>) -> Stateful<gpui::Div> {
    let page = item.page;
    let entity = cx.weak_entity();
    let view = ui::settings::search::SearchResultView {
        id: &item.id,
        title: &item.title,
        description: &item.description,
        page_name: &item.page_name,
        owner: &item.owner,
    };
    ui::settings::search::render_result_row(theme, &view, move |_, _, cx| {
        let _ = entity.update(cx, |screen, cx| screen.navigate(page, cx));
    })
}

/// 记忆设置写入全局配置的补丁。
fn memory_patch(memory: MemorySettings) -> ConfigPatch {
    let auto_inject = match memory.auto_inject {
        MemoryInjectionMode::Off => MemoryAutoInject::Off,
        MemoryInjectionMode::Trigger => MemoryAutoInject::Trigger,
        MemoryInjectionMode::Vector => MemoryAutoInject::Vector,
    };
    ConfigPatch {
        memory: Some(Some(MemoryConfig {
            auto_inject: Some(auto_inject),
            max_injected_chars: Some(u64::from(memory.max_injected_chars)),
            max_entries: Some(u64::from(memory.max_entries)),
        })),
        ..ConfigPatch::default()
    }
}

fn apply_key_edit(target: &mut String, event: &KeyDownEvent) -> bool {
    let key = event.keystroke.key.to_lowercase();

    if key == "backspace" {
        return target.pop().is_some();
    }

    if key == "escape" {
        if target.is_empty() {
            return false;
        }
        target.clear();
        return true;
    }

    if let Some(ch) = event.keystroke.key_char.as_deref() {
        if !ch.is_empty() && !ch.chars().any(|c| c.is_control()) {
            target.push_str(ch);
            return true;
        }
    }

    false
}

fn search_servers() -> Vec<SettingsSearchServer> {
    vec![SettingsSearchServer {
        key: "local".to_string(),
        name: "本地服务器".to_string(),
        connected: true,
        projects: vec![SettingsSearchProject {
            id: "project-local".to_string(),
            name: "Vulkara".to_string(),
            worktree: "/projects/vulkara".to_string(),
            custom_icon: false,
        }],
    }]
}
