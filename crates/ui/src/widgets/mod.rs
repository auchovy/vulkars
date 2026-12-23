// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 基础控件库：纯 GPUI `div` 样式组合，颜色全部来自 [`theme::Theme`]，
//! 尺寸、圆角与字号注明所对应的 CSS 控件规则或 token。
//!
//! 每个组件在独立子模块中实现，这里只做模块声明与统一导出。

mod accent_button;
mod badge;
mod button;
mod card;
mod checkbox;
mod dialog;
mod edge_fade;
mod empty_state;
mod field_label;
mod focus;
mod hairline;
mod input_box;
mod list_row;
mod option;
mod overlay;
mod popover;
mod progress_ring;
mod scroll_bar;
mod search_input;
mod section_label;
mod segmented;
mod select;
mod selection;
mod sidebar_toggle;
mod slider;
mod spinner;
mod stat;
mod step_chip;
mod subtle_button;
mod suggestion_row;
mod surface;
mod switch;
mod tab_chip;
mod text_input;

pub use accent_button::accent_button;
pub use badge::{BadgeVariant, badge};
pub use button::{ButtonVariant, button};
pub use card::card;
pub use checkbox::checkbox;
pub use dialog::dialog;
pub use edge_fade::{edge_fade, edge_fade_when};
pub use empty_state::empty_state;
pub use field_label::field_label;
pub use focus::blur_on_press;
pub use hairline::{hairline, vertical_hairline};
pub use input_box::input_box;
pub use list_row::list_row;
pub use option::{chip, chip_group, choice_card, option_card, option_row};
pub use overlay::overlay;
pub use popover::popover;
pub use progress_ring::progress_ring;
pub use scroll_bar::{ScrollBarDrag, ScrollBarEvent, ScrollMetrics, scroll_bar};
pub use search_input::search_input;
pub use section_label::section_label;
pub use segmented::{SegmentedDrag, SegmentedEvent, segmented};
pub use select::select;
pub use selection::{
    SelectableText, SelectionEvent, SelectionHandle, TextPosition, layer as selection_layer,
};
pub use sidebar_toggle::sidebar_toggle;
pub use slider::{SliderDrag, SliderEvent, slider};
pub use spinner::{Spinner, SpinnerState, spinner};
pub use stat::stat;
pub use step_chip::step_chip;
pub use subtle_button::subtle_button;
pub use suggestion_row::suggestion_row;
pub use surface::{composer_overlay, floating, surface};
pub use switch::switch;
pub use tab_chip::tab_chip;
pub use text_input::{
    TextInputKey, TextInputState, TextInputView, char_range_bytes, char_range_to_utf16,
    char_to_utf16, handle_text_input_key, marked_underline_highlight, marked_utf16_range,
    search_text_input, select_utf16_range, text_input, utf16_selection, utf16_text_for_range,
    utf16_to_char, utf16_to_char_range,
};
