// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 设置界面共用的组合组件：弹窗外壳、导航、搜索、页面骨架与行内控件。
//!
//! 组件只接收借用视图与 `Window`/`App` 级回调；页面状态、设置读写与跳转动作
//! 由 app 层接线。

mod controls;
pub mod dialog;
mod layout;
pub mod search;
pub mod sidebar;

pub use controls::{
    action_button, cycle_button, navigate_button, segmented, toggle,
};
pub use layout::{
    about_intro, card, chip, controls_row, empty_state, note, page_body, page_header, row,
    search_row, section,
};
