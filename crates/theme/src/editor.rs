// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 代码编辑器的字体、状态栏与 diff 行标记配色常量。
//!
//! 配色配套内嵌的 VS Code Dark+ 编辑器主题；应用层组件不直接写字面色值。

/// 编辑器与状态栏字体。
pub const FONT_FAMILY: &str = super::typography::MONO_FAMILY;
/// 编辑区字号与行高。
pub const FONT_SIZE: f32 = 13.;
pub const LINE_HEIGHT: f32 = 21.;
/// 底部状态栏底色与前景色。
pub const STATUS_BAR_BG: u32 = 0x007acc;
pub const STATUS_BAR_FG: u32 = 0xffffff;
/// diff 行标记、顶部统计与概览标尺三色。
pub const DIFF_ADDED: u32 = 0x3fb950;
pub const DIFF_REMOVED: u32 = 0xf85149;
pub const DIFF_MODIFIED: u32 = 0x58a6ff;
pub const DIFF_ADDED_BG: u32 = 0x2ea04326;
pub const DIFF_REMOVED_BG: u32 = 0xf851491f;
pub const DIFF_MODIFIED_BG: u32 = 0x58a6ff1f;
pub const DIFF_ADDED_OVERVIEW: u32 = 0x2ea043cc;
pub const DIFF_REMOVED_OVERVIEW: u32 = 0xf85149cc;
pub const DIFF_MODIFIED_OVERVIEW: u32 = 0x58a6ffcc;
