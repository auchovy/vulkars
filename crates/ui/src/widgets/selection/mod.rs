// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 可选中文本与跨块选区：登记文本块布局并绘制选区高亮。
//!
//! 时间线里的每个 Markdown 文本块在 `prepaint` 阶段把布局注册到
//! [`SelectionHandle`]，绘制时先画选区高亮再画文本。
//!
//! 选区状态与文本元素分别定义在 `state` 和 `text`。

mod state;
mod text;

pub use state::{SelectionHandle, TextPosition};
pub use text::SelectableText;
