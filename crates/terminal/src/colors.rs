// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 终端配色与 ANSI 颜色解析。
//!
//! 16 个基础色由 UI 从主题注入；256 色立方、灰阶与 Dim 色按固定规则推导。
//! 快照中的每个单元格都已解析成最终 RGB，渲染层不再处理颜色分支。

use alacritty_terminal::vte::ansi::{Color, NamedColor, Rgb as VteRgb};

/// DIM 属性把前景压暗到原亮度的 2/3。
const DIM_FACTOR: f32 = 2. / 3.;

/// sRGB 颜色，每个通道 0..=255。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    pub(crate) fn from_vte(rgb: VteRgb) -> Self {
        Self::new(rgb.r, rgb.g, rgb.b)
    }

    pub(crate) fn to_vte(self) -> VteRgb {
        VteRgb { r: self.r, g: self.g, b: self.b }
    }

    /// 按 DIM 系数压暗。
    pub(crate) fn dim(self) -> Self {
        let scale = |channel: u8| (channel as f32 * DIM_FACTOR).round() as u8;
        Self::new(scale(self.r), scale(self.g), scale(self.b))
    }
}

/// 终端调色板：默认前景、背景、光标与 16 个 ANSI 基础色。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    pub foreground: Rgb,
    pub background: Rgb,
    pub cursor: Rgb,
    pub ansi: [Rgb; 16],
}

impl Default for Palette {
    fn default() -> Self {
        Self {
            foreground: Rgb::new(0xee, 0xee, 0xee),
            background: Rgb::new(0x1e, 0x1e, 0x1e),
            cursor: Rgb::new(0xee, 0xee, 0xee),
            // xterm 默认 16 色。
            ansi: [
                Rgb::new(0x00, 0x00, 0x00),
                Rgb::new(0xcd, 0x00, 0x00),
                Rgb::new(0x00, 0xcd, 0x00),
                Rgb::new(0xcd, 0xcd, 0x00),
                Rgb::new(0x00, 0x00, 0xee),
                Rgb::new(0xcd, 0x00, 0xcd),
                Rgb::new(0x00, 0xcd, 0xcd),
                Rgb::new(0xe5, 0xe5, 0xe5),
                Rgb::new(0x7f, 0x7f, 0x7f),
                Rgb::new(0xff, 0x00, 0x00),
                Rgb::new(0x00, 0xff, 0x00),
                Rgb::new(0xff, 0xff, 0x00),
                Rgb::new(0x5c, 0x5c, 0xff),
                Rgb::new(0xff, 0x00, 0xff),
                Rgb::new(0x00, 0xff, 0xff),
                Rgb::new(0xff, 0xff, 0xff),
            ],
        }
    }
}

impl Palette {
    /// 解析单元格的前景或背景颜色。
    pub(crate) fn resolve(&self, color: Color) -> Rgb {
        match color {
            Color::Named(named) => self.resolve_index(named as usize),
            Color::Indexed(index) => self.resolve_index(index as usize),
            Color::Spec(rgb) => Rgb::from_vte(rgb),
        }
    }

    /// 解析颜色索引：0..16 ANSI、16..232 色立方、232..256 灰阶，
    /// 256..269 为同 `NamedColor` 编号的默认与 Dim 颜色。
    pub(crate) fn resolve_index(&self, index: usize) -> Rgb {
        match index {
            0..=15 => self.ansi[index],
            16..=231 => {
                let cube = index - 16;
                // 色立方每通道取值 0、95、135、175、215、255。
                let level = |value: usize| -> u8 {
                    if value == 0 {
                        0
                    } else {
                        (55 + value * 40) as u8
                    }
                };
                Rgb::new(
                    level(cube / 36),
                    level((cube % 36) / 6),
                    level(cube % 6),
                )
            }
            232..=255 => {
                let gray = (8 + (index - 232) * 10) as u8;
                Rgb::new(gray, gray, gray)
            }
            index if index == NamedColor::Foreground as usize => self.foreground,
            index if index == NamedColor::Background as usize => self.background,
            index if index == NamedColor::Cursor as usize => self.cursor,
            259..=266 => self.ansi[index - 259].dim(),
            index if index == NamedColor::BrightForeground as usize => self.foreground,
            index if index == NamedColor::DimForeground as usize => self.foreground.dim(),
            _ => self.foreground,
        }
    }
}
