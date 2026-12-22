// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use gpui::{Div, ElementId, Stateful, prelude::*};

use theme::Theme;

use super::surface::floating;

/// 对话框表面：在 [`floating`] 材质之上纵向排列并裁剪溢出，
/// 具体宽度与间距由业务按内容尺寸通过样式覆盖设置。
pub fn dialog(theme: &Theme, id: impl Into<ElementId>) -> Stateful<Div> {
    floating(theme, id).flex().flex_col().overflow_hidden()
}
