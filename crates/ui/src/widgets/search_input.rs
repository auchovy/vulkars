// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use gpui::{CursorStyle, Div, SharedString, div, prelude::*, px};

use theme::{Theme, ui_rem};

/// 搜索输入框外壳：与文本输入框共用外观，前置搜索图标占位字形。
/// 来源 text-input.css；图标色取 --v2-icon-icon-muted。
pub fn search_input(theme: &Theme, value: &str, placeholder: &str) -> Div {
    input_shell(theme, value, placeholder, false, Some("⌕"))
}

fn input_shell(
    theme: &Theme,
    value: &str,
    placeholder: &str,
    disabled: bool,
    leading: Option<&'static str>,
) -> Div {
    let colors = theme.colors;
    let empty = value.is_empty();
    let text: SharedString = if empty {
        placeholder.to_owned().into()
    } else {
        value.to_owned().into()
    };
    let text_color = if empty {
        colors.text_muted
    } else {
        colors.text_base
    };

    let shell = div()
        .h(px(28.))
        .w(px(280.))
        .flex()
        .items_center()
        .gap(px(8.))
        .px(px(8.))
        .rounded(px(12.))
        .bg(colors.main_bg)
        .shadow(theme.input_shadow())
        .text_size(ui_rem(14.))
        .line_height(ui_rem(20.))
        .text_color(text_color);

    let shell = match leading {
        Some(glyph) => shell.child(
            div()
                .flex_shrink_0()
                .text_size(ui_rem(14.))
                .line_height(ui_rem(20.))
                .text_color(colors.text_muted)
                .child(glyph),
        ),
        None => shell,
    };

    let shell = shell.child(text);
    if disabled {
        shell.opacity(0.5).cursor(CursorStyle::OperationNotAllowed)
    } else {
        shell.cursor(CursorStyle::IBeam)
    }
}
