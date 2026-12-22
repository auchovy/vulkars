// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 全局字体配置：界面与 Markdown 共用的字体族、CJK 回退、默认字号与行高。
//!
//! 取值对齐 Electron `theme.css` 的 `--font-family-sans-default`、
//! `--font-size-base` 与 `--line-height-base`；界面根元素统一继承这里的
//! 设置，业务模块不再各自写死字体族。

use gpui::{Font, FontFallbacks, Rems, SharedString};

/// 界面主字体；GPUI 将 `.SystemUIFont` 解析为平台系统 UI 字体
/// （macOS 为 SF Pro Text，与 Electron 首选字体一致）。
pub const SANS_FAMILY: &str = ".SystemUIFont";
/// 等宽字体族；CSS 的 `--font-family-mono-default` 以 Menlo 开头。
pub const MONO_FAMILY: &str = "Menlo";
/// 代码块与行内代码的默认等宽字体：取各平台自带的等宽字体，
/// Windows 没有 Menlo，落到 Consolas 才不会退化成比例字体。
pub const CODE_MONO_FAMILY: &str = if cfg!(target_os = "macos") {
    "Menlo"
} else {
    "Consolas"
};
/// 与 Electron 字体栈一致的 CJK 回退，避免中文落到缺字字体。
const CJK_FALLBACKS: [&str; 2] = ["PingFang SC", "Microsoft YaHei"];
/// Electron `--font-size-base`：界面默认字号（`body` 14px）。
pub const BASE_FONT_SIZE: f32 = 14.;
/// Electron `--line-height-base`：界面默认行高（`body` 22px）。
pub const BASE_LINE_HEIGHT: f32 = 22.;
/// 正文字号的合法范围，超出范围或非法值回退默认字号。
const MIN_FONT_SIZE: f32 = 8.;
const MAX_FONT_SIZE: f32 = 32.;

/// 把按默认界面字号设计的像素值换算为随界面字号缩放的 rem 长度。
pub fn ui_rem(pixels: f32) -> Rems {
    Rems(pixels / BASE_FONT_SIZE)
}

/// 全局字体配置；界面默认样式与 Markdown 正文都从这里取值。
#[derive(Clone, Debug)]
pub struct Typography {
    pub sans: SharedString,
    pub mono: SharedString,
    /// 代码块与行内代码的等宽字体，只影响 Markdown 渲染。
    pub code_mono: SharedString,
    /// 界面字号；作为窗口 rem 基准，非正文界面元素随它缩放。
    pub ui_size: f32,
    pub base_size: f32,
    pub base_line_height: f32,
}

impl Default for Typography {
    fn default() -> Self {
        Self::new("", "", BASE_FONT_SIZE, BASE_FONT_SIZE)
    }
}

impl Typography {
    /// 按字体族设置、界面字号与正文字号构造；字体族留空、无效或为通用族时使用默认字体。
    pub fn new(sans: &str, mono: &str, ui_size: f32, base_size: f32) -> Self {
        let ui_size = clamp_font_size(ui_size);
        let base_size = clamp_font_size(base_size);
        Self {
            sans: resolve_family(sans, SANS_FAMILY),
            mono: resolve_family(mono, MONO_FAMILY),
            code_mono: resolve_family(mono, CODE_MONO_FAMILY),
            ui_size,
            base_size,
            base_line_height: base_size * BASE_LINE_HEIGHT / BASE_FONT_SIZE,
        }
    }

    /// 界面元素相对默认界面字号的缩放倍数。
    pub fn ui_scale(&self) -> f32 {
        self.ui_size / BASE_FONT_SIZE
    }

    /// 把按默认界面字号设计的像素值换算为当前界面字号下的像素值。
    pub fn ui_px(&self, pixels: f32) -> f32 {
        pixels * self.ui_scale()
    }

    /// 正文相对默认正文的缩放倍数。
    pub fn body_scale(&self) -> f32 {
        self.base_size / BASE_FONT_SIZE
    }

    /// 把按默认正文字号设计的像素值换算为当前正文字号下的像素值。
    pub fn body_size(&self, pixels: f32) -> f32 {
        pixels * self.body_scale()
    }

    /// 界面字体：用户指定的字体族或平台系统 UI 字体，加 CJK 回退。
    pub fn sans_font(&self) -> Font {
        family_font(self.sans.clone())
    }

    /// 终端等场景使用的等宽字体。
    pub fn mono_font(&self) -> Font {
        family_font(self.mono.clone())
    }

    /// 代码块与行内代码渲染使用的等宽字体。
    pub fn code_mono_font(&self) -> Font {
        family_font(self.code_mono.clone())
    }
}

fn clamp_font_size(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(MIN_FONT_SIZE, MAX_FONT_SIZE)
    } else {
        BASE_FONT_SIZE
    }
}

/// 用给定字体族构造带 CJK 回退的界面字体。
fn family_font(family: SharedString) -> Font {
    Font {
        family,
        fallbacks: Some(cjk_fallbacks()),
        ..Default::default()
    }
}

/// 取字体族设置里的首个字体名；支持 `"Microsoft YaHei", sans-serif` 这类
/// 带引号、逗号分隔的写法。留空时返回 `fallback`。
fn resolve_family(input: &str, fallback: &str) -> SharedString {
    let Some(name) = input.split(',').find_map(|part| {
        let name = part.trim().trim_matches(['"', '\'']).trim();
        (!name.is_empty()).then(|| name.to_owned())
    }) else {
        return fallback.into();
    };
    if is_generic_family(&name) {
        return fallback.into();
    }
    name.into()
}

/// CSS 通用字体族在 GPUI 里没有独立字体，交给默认字体处理。
fn is_generic_family(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "serif"
            | "sans-serif"
            | "monospace"
            | "cursive"
            | "fantasy"
            | "system-ui"
            | "-apple-system"
            | "ui-serif"
            | "ui-sans-serif"
            | "ui-monospace"
            | "ui-rounded"
            | "emoji"
            | "math"
            | "fangsong"
    )
}

fn cjk_fallbacks() -> FontFallbacks {
    let fonts = CJK_FALLBACKS
        .iter()
        .map(|name| (*name).to_owned())
        .collect();
    FontFallbacks::from_fonts(fonts)
}
