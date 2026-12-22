// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 主题 token 与主题定义：配色、布局尺寸、阴影和编辑器 token。
//!
//! 每个主题必须同时提供浅色和深色两种模式；当前内置主题为 VK。

pub mod editor;
pub mod themes;
pub mod typography;

mod colors;
mod layout;

use std::sync::{OnceLock, RwLock};

use gpui::{BoxShadow, WindowAppearance, px, rgba};

pub use colors::Colors;
pub use layout::Layout;
pub use themes::{ThemeDefinition, ThemeMode, Vk};
pub use typography::{BASE_FONT_SIZE, BASE_LINE_HEIGHT, Typography, ui_rem};

/// 应用外观设置映射到主题的配置。
#[derive(Clone, Debug, PartialEq)]
pub struct ThemeConfig {
    /// 强制浅色或深色；`None` 表示跟随窗口外观。
    pub mode: Option<ThemeMode>,
    pub sans: String,
    pub mono: String,
    pub ui_size: f32,
    pub base_size: f32,
}

impl Default for ThemeConfig {
    fn default() -> Self {
        Self {
            mode: None,
            sans: String::new(),
            mono: String::new(),
            ui_size: BASE_FONT_SIZE,
            base_size: BASE_FONT_SIZE,
        }
    }
}

struct ResolvedTheme {
    mode: Option<ThemeMode>,
    typography: Typography,
}

fn resolved_theme() -> &'static RwLock<ResolvedTheme> {
    static RESOLVED: OnceLock<RwLock<ResolvedTheme>> = OnceLock::new();
    RESOLVED.get_or_init(|| {
        RwLock::new(ResolvedTheme {
            mode: None,
            typography: Typography::default(),
        })
    })
}

/// 写入全局界面外观；之后构造的 [`Theme`] 都使用这份配置。
pub fn set_config(config: ThemeConfig) {
    let resolved = ResolvedTheme {
        mode: config.mode,
        typography: Typography::new(&config.sans, &config.mono, config.ui_size, config.base_size),
    };
    match resolved_theme().write() {
        Ok(mut guard) => *guard = resolved,
        Err(poisoned) => *poisoned.into_inner() = resolved,
    }
}

fn config_snapshot() -> (Option<ThemeMode>, Typography) {
    let guard = match resolved_theme().read() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    (guard.mode, guard.typography.clone())
}

/// 当前生效的主题快照。
#[derive(Clone)]
pub struct Theme {
    pub colors: Colors,
    pub layout: Layout,
    pub typography: Typography,
    pub is_dark: bool,
}

impl Theme {
    /// 用指定主题定义和模式构造主题。
    pub fn from_definition<T: ThemeDefinition>(mode: ThemeMode) -> Self {
        Self::with_typography::<T>(mode, Typography::default())
    }

    fn with_typography<T: ThemeDefinition>(mode: ThemeMode, typography: Typography) -> Self {
        let colors = match mode {
            ThemeMode::Light => T::light(),
            ThemeMode::Dark => T::dark(),
        };
        Self {
            colors,
            layout: Layout::default(),
            typography,
            is_dark: mode.is_dark(),
        }
    }

    /// 用指定模式构造默认主题 VK。
    pub fn from_mode(mode: ThemeMode) -> Self {
        Self::from_definition::<Vk>(mode)
    }

    pub fn light() -> Self {
        Self::from_mode(ThemeMode::Light)
    }

    pub fn dark() -> Self {
        Self::from_mode(ThemeMode::Dark)
    }

    /// 按窗口外观与全局外观配置构造默认主题 VK。
    ///
    /// 配置强制配色方案时忽略窗口外观；字体族与字号始终取配置值。
    pub fn from_appearance(appearance: WindowAppearance) -> Self {
        let (mode, typography) = config_snapshot();
        let mode = mode.unwrap_or_else(|| ThemeMode::from_appearance(appearance));
        Self::with_typography::<Vk>(mode, typography)
    }

    /// --v2-elevation-floating：与 theme.css 的 4 层阴影逐层一致。
    /// 浅色第 3 层用 0.5px 扩散描边，第 4 层为全透明占位；
    /// 深色第 3 层为白色 0.5px 描边，第 4 层为顶部 -0.5px 高光。
    pub fn menu_shadow(&self) -> Vec<BoxShadow> {
        if self.is_dark {
            vec![
                BoxShadow::new(px(0.), px(8.), rgba(0x0000004d).into()).blur_radius(px(16.)),
                BoxShadow::new(px(0.), px(4.), rgba(0x0000004d).into()).blur_radius(px(8.)),
                BoxShadow::new(px(0.), px(0.), rgba(0xffffff29).into()).spread_radius(px(0.5)),
                BoxShadow::new(px(0.), px(-0.5), rgba(0xffffff0f).into()),
            ]
        } else {
            vec![
                BoxShadow::new(px(0.), px(8.), rgba(0x0000000a).into()).blur_radius(px(16.)),
                BoxShadow::new(px(0.), px(4.), rgba(0x00000014).into()).blur_radius(px(8.)),
                BoxShadow::new(px(0.), px(0.), rgba(0x0000001f).into()).spread_radius(px(0.5)),
                BoxShadow::new(px(0.), px(0.), rgba(0x00000000).into()),
            ]
        }
    }

    /// composer 浮层（模型卡片等）的外圈描边与投影：对应 overlay.css 的
    /// `0 0 0 var(--hairline) var(--v2-border-border-base)` 叠加
    /// `--v2-elevation-floating` 四层阴影。
    pub fn composer_overlay_shadow(&self) -> Vec<BoxShadow> {
        if self.is_dark {
            vec![
                BoxShadow::new(px(0.), px(0.), rgba(0xffffff1a).into()).spread_radius(px(0.5)),
                BoxShadow::new(px(0.), px(8.), rgba(0x0000004d).into()).blur_radius(px(16.)),
                BoxShadow::new(px(0.), px(4.), rgba(0x0000004d).into()).blur_radius(px(8.)),
                BoxShadow::new(px(0.), px(0.), rgba(0xffffff29).into()).spread_radius(px(0.5)),
                BoxShadow::new(px(0.), px(-0.5), rgba(0xffffff0f).into()),
            ]
        } else {
            vec![
                BoxShadow::new(px(0.), px(0.), rgba(0x0000001a).into()).spread_radius(px(0.5)),
                BoxShadow::new(px(0.), px(8.), rgba(0x0000000a).into()).blur_radius(px(16.)),
                BoxShadow::new(px(0.), px(4.), rgba(0x00000014).into()).blur_radius(px(8.)),
                BoxShadow::new(px(0.), px(0.), rgba(0x0000001f).into()).spread_radius(px(0.5)),
            ]
        }
    }

    /// --v2-replica-shadow-composer：输入卡片的外描边与两层投影。
    pub fn composer_shadow(&self) -> Vec<BoxShadow> {
        if self.is_dark {
            vec![
                BoxShadow::new(px(0.), px(0.), rgba(0xffffff1a).into()).spread_radius(px(0.5)),
                BoxShadow::new(px(0.), px(1.), rgba(0x00000066).into()).blur_radius(px(2.)),
                BoxShadow::new(px(0.), px(10.), rgba(0x0000008c).into())
                    .blur_radius(px(26.))
                    .spread_radius(px(-14.)),
                BoxShadow::new(px(0.), px(0.5), rgba(0xffffff0f).into()).inset(),
            ]
        } else {
            vec![
                BoxShadow::new(px(0.), px(0.), rgba(0x00000017).into()).spread_radius(px(0.5)),
                BoxShadow::new(px(0.), px(1.), rgba(0x0000000d).into()).blur_radius(px(2.)),
                BoxShadow::new(px(0.), px(10.), rgba(0x00000029).into())
                    .blur_radius(px(26.))
                    .spread_radius(px(-14.)),
            ]
        }
    }

    /// 滑块手柄的描边与投影；对应 variant-slider.css 的
    /// `--composer-variant-thumb-shadow`。
    pub fn slider_thumb_shadow(&self) -> Vec<BoxShadow> {
        let (ring, drop) = if self.is_dark {
            (0x16161673, 0x1616168c)
        } else {
            (0x16161614, 0x16161647)
        };
        vec![
            BoxShadow::new(px(0.), px(0.), rgba(ring).into()).spread_radius(px(1.)),
            BoxShadow::new(px(0.), px(1.), rgba(drop).into()).blur_radius(px(3.)),
        ]
    }

    /// --v2-elevation-input：输入框的 3 层阴影，逐层对应 theme.css。
    pub fn input_shadow(&self) -> Vec<BoxShadow> {
        if self.is_dark {
            vec![
                BoxShadow::new(px(0.), px(1.), rgba(0x00000000).into()).blur_radius(px(2.)),
                BoxShadow::new(px(0.), px(0.), rgba(0xffffff29).into()).spread_radius(px(0.5)),
                BoxShadow::new(px(0.), px(-0.5), rgba(0xffffff0f).into()),
            ]
        } else {
            vec![
                BoxShadow::new(px(0.), px(1.), rgba(0x0000001a).into()).blur_radius(px(1.5)),
                BoxShadow::new(px(0.), px(0.), rgba(0x00000024).into()).spread_radius(px(0.5)),
                BoxShadow::new(px(0.), px(0.), rgba(0x00000000).into()),
            ]
        }
    }
}
