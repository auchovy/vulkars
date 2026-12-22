// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 设置页与设置模型（对应 `packages/app/src/settings`）。

pub mod model;
pub mod pages;
pub mod screen;
pub mod search;
pub mod storage;
pub(crate) mod view;

pub use model::{AppearanceSettings, Settings};
pub use screen::{Screen, SettingsCommand};

use crate::navigation::SettingsPage;

pub(crate) fn to_ui_section(page: SettingsPage) -> crate::settings::view::sidebar::Section {
    use crate::settings::view::sidebar::Section;
    match page {
        SettingsPage::General => Section::General,
        SettingsPage::Providers => Section::Providers,
    }
}

pub(crate) fn from_ui_section(section: crate::settings::view::sidebar::Section) -> SettingsPage {
    use crate::settings::view::sidebar::Section;
    match section {
        Section::General => SettingsPage::General,
        Section::Providers => SettingsPage::Providers,
    }
}
