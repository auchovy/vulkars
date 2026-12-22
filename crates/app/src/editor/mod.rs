// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 代码编辑器：把内置的 `gpui-monaco` 接到 Vulkara 应用。
//!
//! 模块边界：
//! - [`init`]：应用启动时注册全局动作、默认快捷键与内置语言语法；
//! - [`theme`]：内嵌的 VS Code Dark+ 编辑器主题；
//! - [`diff`]：git 基线到当前文档的整行 diff 标记与统计；
//! - [`screen`]：`root.rs` 挂载的 [`Screen`] 实体，负责编辑器、顶部文件栏与底部状态栏。
//!
//! 接入要点：应用入口在创建窗口前调用一次 [`init`]；`root.rs` 用
//! `cx.new(editor::Screen::new)` 持有 [`Screen`]，打开文件时调用
//! [`Screen::open`]，保存成功后调用 [`Screen::mark_saved`]，点击/快捷键
//! 切回编辑器时调用 [`Screen::focus`]。

pub mod diff;
pub mod screen;
pub mod theme;
pub(crate) mod view;

pub use diff::DiffSummary;
pub use screen::{OpenFile, Screen};

use gpui::App;

/// 注册 `gpui-monaco` 的全局动作、默认快捷键与语言注册表。
///
/// 必须在创建任何 `TextModel` / `CodeEditor` 之前、应用启动阶段调用一次；
/// 重复调用会重复注册默认快捷键，不要放进每次开窗的代码路径。
pub fn init(cx: &mut App) {
    gpui_monaco::init(cx);
    gpui_monaco::set_language_registry(cx, gpui_monaco_languages::registry());
}
