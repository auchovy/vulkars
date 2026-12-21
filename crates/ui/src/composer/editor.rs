// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 多行输入编辑器的受控视觉区域：占位光标、文本行与输入层叠放。

use gpui::{Div, IntoElement, Stateful, div, prelude::*, px};

use crate::theme::Theme;

pub const TEXT_SIZE: f32 = 15.;
pub const LINE_HEIGHT: f32 = 22.;

/// 受控编辑器只读视图；`cursor` 仅在聚焦时给出字符索引。
pub struct EditorView<'a> {
    pub text: &'a str,
    pub cursor: Option<usize>,
    pub placeholder: &'a str,
    pub focused: bool,
}

/// 输入法层：铺满文本区域的绝对定位容器。
pub fn input_layer(child: impl IntoElement) -> Div {
    div()
        .absolute()
        .top(px(0.))
        .left(px(0.))
        .w_full()
        .h_full()
        .child(child)
}

/// 渲染受控编辑器；焦点、鼠标与键盘事件由宿主挂到返回元素上。
pub fn render(theme: &Theme, view: &EditorView<'_>, input_layer: impl IntoElement) -> Stateful<Div> {
    let body = if view.text.is_empty() {
        placeholder_row(theme, view.placeholder, view.focused)
    } else {
        div()
            .flex()
            .flex_col()
            .children(
                display_lines(view.text, view.cursor)
                    .into_iter()
                    .map(|line| div().h(px(LINE_HEIGHT)).flex().items_center().child(line)),
            )
    };
    let body = div().relative().w_full().child(body).child(input_layer);

    div()
        .id("composer-editor")
        .w_full()
        .flex()
        .flex_col()
        .pt(px(16.))
        .pr(px(8.))
        .pb(px(16.))
        .pl(px(18.))
        .text_size(px(TEXT_SIZE))
        .line_height(px(LINE_HEIGHT))
        .text_color(theme.colors.text_base)
        .cursor_text()
        .child(body)
}

fn placeholder_row(theme: &Theme, placeholder: &str, focused: bool) -> Div {
    div()
        .relative()
        .h(px(LINE_HEIGHT))
        .flex()
        .items_center()
        .when(focused, |el| {
            el.child(
                div()
                    .absolute()
                    .left(px(0.))
                    .top(px(3.))
                    .w(px(1.5))
                    .h(px(16.))
                    .bg(theme.colors.text_base),
            )
        })
        .child(
            div()
                .text_color(theme.colors.text_secondary)
                .child(placeholder.to_string()),
        )
}

/// 在光标处插入光标字符，保证选区与换行时的光标位置可见。
fn display_lines(text: &str, cursor: Option<usize>) -> Vec<String> {
    let mut output = String::new();
    for (index, ch) in text.chars().enumerate() {
        if cursor == Some(index) {
            output.push('▏');
        }
        output.push(ch);
    }
    if let Some(cursor) = cursor {
        if cursor >= text.chars().count() {
            output.push('▏');
        }
    }
    output.split('\n').map(str::to_owned).collect()
}
