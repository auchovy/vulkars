// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 分段控件。
//!
//! 拖动状态与交互事件定义在 `state`，GPUI 渲染与指针交互在 `view`。

mod state;
mod view;

pub use state::{SegmentedDrag, SegmentedEvent};
pub use view::segmented;
