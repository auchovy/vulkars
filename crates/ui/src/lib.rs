// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! Vulkara 的 GPUI 设计系统：图标、基础控件、文本选区与 Markdown 渲染。
//!
//! 配色和尺寸 token 位于独立的 `theme` crate。组件不直接写色值；各功能模块
//! 用这里的通用组件组合出业务页面。

pub mod icons;
pub mod markdown;
pub mod selection;
pub mod widgets;
