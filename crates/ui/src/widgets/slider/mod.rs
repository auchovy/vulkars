// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 离散滑块。
//!
//! 拖动状态与交互事件定义在 `state`，GPUI 渲染与指针交互在 `view`。

mod state;
mod view;

pub use state::{SliderDrag, SliderEvent};
pub use view::slider;
