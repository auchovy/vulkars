// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 设置页与设置模型（对应 `packages/app/src/settings`）。

pub mod model;
pub mod pages;
pub mod screen;
pub mod search;
pub mod storage;
pub(crate) mod view;

pub use model::{
    AppearanceSettings, CollapseTiming, ExperimentalSettings, FollowUpBehavior, GeneralSettings,
    KEYBIND_RENAMES, MEMORY_INJECTION_BUDGET_TIERS, MEMORY_LISTING_LIMIT_TIERS,
    MemoryInjectionMode, MemorySettings, MobileTitlebarPosition, NotificationsSettings,
    PermissionsSettings, ReduceMotion, SETTINGS_KEY, Settings, SoundsSettings, TimelineWidth,
    TranscriptView, WorkspaceDefaultDestination, WorkspacesSettings, auto_approves,
    auto_approves_on_server, migrate, normalize_font_family, project_settings_key,
};
pub use screen::{Screen, SettingsCommand};

use crate::navigation::SettingsPage;

/// 设置分页的中文标签；左侧导航与搜索结果共用。
pub fn page_label(page: SettingsPage) -> &'static str {
    to_ui_section(page).label()
}

pub(crate) fn to_ui_section(page: SettingsPage) -> crate::settings::view::sidebar::Section {
    use crate::settings::view::sidebar::Section;
    match page {
        SettingsPage::General => Section::General,
        SettingsPage::Appearance => Section::Appearance,
        SettingsPage::Keybinds => Section::Keybinds,
        SettingsPage::Permissions => Section::Permissions,
        SettingsPage::Workspaces => Section::Workspaces,
        SettingsPage::Experimental => Section::Experimental,
        SettingsPage::Notifications => Section::Notifications,
        SettingsPage::Memory => Section::Memory,
        SettingsPage::Models => Section::Models,
        SettingsPage::Providers => Section::Providers,
        SettingsPage::Servers => Section::Servers,
        SettingsPage::Trash => Section::Trash,
        SettingsPage::About => Section::About,
    }
}

pub(crate) fn from_ui_section(section: crate::settings::view::sidebar::Section) -> SettingsPage {
    use crate::settings::view::sidebar::Section;
    match section {
        Section::General => SettingsPage::General,
        Section::Appearance => SettingsPage::Appearance,
        Section::Keybinds => SettingsPage::Keybinds,
        Section::Permissions => SettingsPage::Permissions,
        Section::Workspaces => SettingsPage::Workspaces,
        Section::Experimental => SettingsPage::Experimental,
        Section::Notifications => SettingsPage::Notifications,
        Section::Memory => SettingsPage::Memory,
        Section::Models => SettingsPage::Models,
        Section::Providers => SettingsPage::Providers,
        Section::Servers => SettingsPage::Servers,
        Section::Trash => SettingsPage::Trash,
        Section::About => SettingsPage::About,
    }
}
