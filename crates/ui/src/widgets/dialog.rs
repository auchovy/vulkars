// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use gpui::{Div, prelude::*, px};

use theme::Theme;

use super::surface::surface;

/// 对话框表面：在 surface 基础上按 dialog.css 固定 480px 阅读宽度，
/// 纵向排列并裁剪溢出；内部间距遵循 dialog.css（头部 20/24/12、正文 0/24/20、底部 8/24/20）。
pub fn dialog(theme: &Theme) -> Div {
    surface(theme)
        .w(px(480.))
        .flex()
        .flex_col()
        .overflow_hidden()
}
