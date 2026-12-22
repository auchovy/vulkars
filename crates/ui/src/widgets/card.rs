// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use gpui::{Div, FontWeight, div, prelude::*, px};

use theme::{Theme, ui_rem};

/// 内容卡片：内边距上 10px / 左右 12px、10px、下 10px（card.css --card-pad-*），
/// 圆角 --radius-md (8px)，字号 --font-size-base (14px)，行高 21px
/// （14px × --line-height-large 150%），元素间距 8px。
/// card.css 默认透明，这里取 --v2-background-bg-layer-02 (raised_bg) 作为独立卡片表面。
pub fn card(theme: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .rounded(px(8.))
        .bg(theme.colors.raised_bg)
        .pt(px(10.))
        .pb(px(10.))
        .pl(px(10.))
        .pr(px(12.))
        .text_size(ui_rem(14.))
        .line_height(ui_rem(21.))
        .font_weight(FontWeight::NORMAL)
        .text_color(theme.colors.text_base)
}
