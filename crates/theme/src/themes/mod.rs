// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 主题定义标准与内置主题。
//!
//! 每个主题必须同时提供浅色和深色两种模式，这是主题的最低标准。

use gpui::WindowAppearance;

use crate::Colors;

/// 浅色或深色外观模式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeMode {
    Light,
    Dark,
}

impl ThemeMode {
    /// 将窗口外观映射为浅色或深色模式。
    pub fn from_appearance(appearance: WindowAppearance) -> Self {
        match appearance {
            WindowAppearance::Light | WindowAppearance::VibrantLight => Self::Light,
            WindowAppearance::Dark | WindowAppearance::VibrantDark => Self::Dark,
        }
    }

    /// 是否为深色模式。
    pub fn is_dark(self) -> bool {
        matches!(self, Self::Dark)
    }
}

/// 主题定义标准：每个主题必须同时提供浅色和深色两套配色。
pub trait ThemeDefinition {
    /// 持久化与外观设置使用的稳定标识。
    const ID: &'static str;
    /// 界面展示的主题名称。
    const NAME: &'static str;
    /// 浅色模式配色。
    fn light() -> Colors;
    /// 深色模式配色。
    fn dark() -> Colors;
}

pub mod vk;

pub use vk::Vk;
