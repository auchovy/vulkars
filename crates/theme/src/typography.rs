// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 全局字体配置：界面与 Markdown 共用的字体族、CJK 回退、默认字号与行高。
//!
//! 取值对齐 Electron `theme.css` 的 `--font-family-sans-default`、
//! `--font-size-base` 与 `--line-height-base`；界面根元素统一继承这里的
//! 设置，业务模块不再各自写死字体族。

use gpui::{Font, FontFallbacks};

/// 界面主字体；GPUI 将 `.SystemUIFont` 解析为平台系统 UI 字体
/// （macOS 为 SF Pro Text，与 Electron 首选字体一致）。
pub const SANS_FAMILY: &str = ".SystemUIFont";
/// 等宽字体族；CSS 的 `--font-family-mono-default` 以 Menlo 开头。
pub const MONO_FAMILY: &str = "Menlo";
/// 与 Electron 字体栈一致的 CJK 回退，避免中文落到缺字字体。
const CJK_FALLBACKS: [&str; 2] = ["PingFang SC", "Microsoft YaHei"];
/// Electron `--font-size-base`：界面默认字号（`body` 14px）。
pub const BASE_FONT_SIZE: f32 = 14.;
/// Electron `--line-height-base`：界面默认行高（`body` 22px）。
pub const BASE_LINE_HEIGHT: f32 = 22.;

/// 全局字体配置；界面默认样式与 Markdown 正文都从这里取值。
#[derive(Clone, Copy, Debug)]
pub struct Typography {
    pub sans: &'static str,
    pub mono: &'static str,
    pub base_size: f32,
    pub base_line_height: f32,
}

impl Default for Typography {
    fn default() -> Self {
        Self {
            sans: SANS_FAMILY,
            mono: MONO_FAMILY,
            base_size: BASE_FONT_SIZE,
            base_line_height: BASE_LINE_HEIGHT,
        }
    }
}

impl Typography {
    /// 界面字体：平台系统 UI 字体加 CJK 回退。
    pub fn sans_font(&self) -> Font {
        Font {
            family: self.sans.into(),
            fallbacks: Some(cjk_fallbacks()),
            ..Default::default()
        }
    }

    /// 代码与 Markdown 行内代码使用的等宽字体。
    pub fn mono_font(&self) -> Font {
        Font {
            family: self.mono.into(),
            fallbacks: Some(cjk_fallbacks()),
            ..Default::default()
        }
    }
}

fn cjk_fallbacks() -> FontFallbacks {
    let fonts = CJK_FALLBACKS.iter().map(|name| (*name).to_owned()).collect();
    FontFallbacks::from_fonts(fonts)
}
