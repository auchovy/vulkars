// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 代码编辑器外壳：顶部文件栏、diff 统计与底部状态栏；编辑器本体由调用方传入。

use gpui::{App, ClickEvent, Div, Hsla, Rgba, Window, div, prelude::*, px, rgb};

use crate::icons::Icon;
use crate::theme::editor as tokens;

/// 编辑器外壳使用的主题色（取自内嵌的 Dark+ 编辑器主题）。
pub struct EditorColors {
    pub background: Hsla,
    pub widget_background: Hsla,
    pub widget_border: Hsla,
    pub foreground: Hsla,
    pub widget_foreground: Hsla,
    pub line_number: Hsla,
}

/// 编辑器外壳的只读视图。
pub struct EditorView<'a> {
    pub file_name: &'a str,
    pub location: Option<&'a str>,
    pub dirty: bool,
    pub added: usize,
    pub removed: usize,
    pub modified: usize,
    pub cursor_line: u32,
    pub cursor_column: u32,
    pub line_ending: &'a str,
    pub language: &'a str,
    pub theme_name: &'a str,
    pub colors: EditorColors,
}

/// 没有打开文档时的空态。
pub fn empty(colors: &EditorColors) -> Div {
    crate::shell::page::panel()
        .items_center()
        .justify_center()
        .bg(colors.background)
        // Windows 主区左上角为圆角，贴角的编辑区背景同样收圆角。
        .when(cfg!(target_os = "windows"), |el| {
            el.rounded_tl(crate::theme::Theme::light().layout.radius_card)
        })
        .text_color(colors.foreground)
        .text_size(px(13.))
        .child("没有打开的文件")
}

/// 渲染编辑器外壳；`editor` 为编辑器实体，`on_close` 在点击关闭按钮时触发。
pub fn render(
    view: &EditorView<'_>,
    editor: impl IntoElement,
    on_close: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Div {
    let colors = &view.colors;
    crate::shell::page::panel()
        .bg(colors.background)
        .when(cfg!(target_os = "windows"), |el| {
            el.rounded_tl(crate::theme::Theme::light().layout.radius_card)
        })
        .text_color(colors.widget_foreground)
        .font_family(tokens::FONT_FAMILY)
        .text_size(px(12.))
        .child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .px_3()
                .py(px(8.))
                .bg(colors.widget_background)
                .border_b_1()
                .border_color(colors.widget_border)
                .child(
                    div()
                        .min_w(px(0.))
                        .truncate()
                        .text_color(colors.foreground)
                        .child(view.file_name.to_owned()),
                )
                .when_some(view.location, |el, location| {
                    el.child(
                        div()
                            .min_w(px(0.))
                            .truncate()
                            .text_color(colors.line_number)
                            .child(location.to_owned()),
                    )
                })
                .when(view.dirty, |el| {
                    el.child(
                        div()
                            .text_color(rgb(tokens::DIFF_MODIFIED))
                            .child("已修改"),
                    )
                })
                .child(div().flex_1())
                .child(stat("+", view.added, rgb(tokens::DIFF_ADDED)))
                .child(stat("-", view.removed, rgb(tokens::DIFF_REMOVED)))
                .child(stat("~", view.modified, rgb(tokens::DIFF_MODIFIED)))
                .child(
                    div()
                        .id("editor-close")
                        .size(px(22.))
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(4.))
                        .cursor_pointer()
                        .hover(|style| style.bg(colors.background))
                        .on_click(on_close)
                        .child(Icon::XmarkSmall.view(12., colors.line_number.into())),
                ),
        )
        .child(div().flex_1().min_h_0().child(editor))
        .child(
            div()
                .flex()
                .items_center()
                .gap_4()
                .px_3()
                .py(px(4.))
                .bg(rgb(tokens::STATUS_BAR_BG))
                .text_color(rgb(tokens::STATUS_BAR_FG))
                .child(format!(
                    "Ln {}, Col {}",
                    view.cursor_line, view.cursor_column
                ))
                .child("UTF-8")
                .child(view.line_ending.to_owned())
                .child(view.language.to_owned())
                .child(div().flex_1())
                .child(view.theme_name.to_owned()),
        )
}

fn stat(glyph: &'static str, count: usize, color: Rgba) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .gap_1()
        .flex_shrink_0()
        .child(div().text_color(color).child(glyph))
        .child(div().text_color(rgb(tokens::STATUS_BAR_FG)).child(count.to_string()))
}
