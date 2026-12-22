// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 代码编辑器外壳：顶部文件栏、diff 统计与底部状态栏；编辑器本体由调用方传入。

use gpui::{App, ClickEvent, Div, Hsla, Rgba, Stateful, Window, div, prelude::*, px, rgb};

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

/// 未保存关闭确认条：提示未保存更改并携带保存、放弃与取消动作。
pub struct CloseConfirm<'a> {
    /// 上一次保存失败的原因。
    pub error: Option<&'a str>,
    pub on_save: Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>,
    pub on_discard: Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>,
    pub on_cancel: Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>,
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

/// 渲染编辑器外壳；`editor` 为编辑器实体，`on_close` 在点击关闭按钮时触发，
/// `confirm` 存在时在顶部显示未保存关闭确认条。
pub fn render(
    view: &EditorView<'_>,
    editor: impl IntoElement,
    on_close: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    confirm: Option<CloseConfirm<'_>>,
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
                    el.child(div().text_color(rgb(tokens::DIFF_MODIFIED)).child("已修改"))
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
        .when_some(confirm, |el, confirm| {
            el.child(confirm_bar(colors, confirm))
        })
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

fn confirm_bar(colors: &EditorColors, confirm: CloseConfirm<'_>) -> Div {
    let mut bar = div()
        .flex()
        .items_center()
        .gap_3()
        .px_3()
        .py(px(6.))
        .bg(colors.widget_background)
        .border_b_1()
        .border_color(colors.widget_border)
        .text_size(px(12.))
        .text_color(colors.foreground)
        .child("此文件有未保存的更改。");
    if let Some(error) = confirm.error {
        bar = bar.child(
            div()
                .text_color(rgb(tokens::DIFF_REMOVED))
                .child(error.to_owned()),
        );
    }
    bar.child(div().flex_1())
        .child(confirm_button(
            colors,
            "editor-close-cancel",
            "取消",
            false,
            confirm.on_cancel,
        ))
        .child(confirm_button(
            colors,
            "editor-close-discard",
            "不保存",
            false,
            confirm.on_discard,
        ))
        .child(confirm_button(
            colors,
            "editor-close-save",
            "保存并关闭",
            true,
            confirm.on_save,
        ))
}

fn confirm_button(
    colors: &EditorColors,
    id: &'static str,
    label: &'static str,
    primary: bool,
    on_click: Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>,
) -> Stateful<Div> {
    let button = div()
        .id(id)
        .h(px(24.))
        .px(px(10.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(4.))
        .cursor_pointer()
        .text_size(px(12.))
        .line_height(px(18.))
        .on_click(move |event, window, cx| on_click(event, window, cx))
        .child(label);
    if primary {
        button
            .bg(rgb(tokens::STATUS_BAR_BG))
            .text_color(rgb(tokens::STATUS_BAR_FG))
            .hover(|style| style.opacity(0.9))
    } else {
        button
            .bg(colors.background)
            .text_color(colors.widget_foreground)
            .hover(|style| style.bg(colors.background).opacity(0.8))
    }
}

fn stat(glyph: &'static str, count: usize, color: Rgba) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .gap_1()
        .flex_shrink_0()
        .child(div().text_color(color).child(glyph))
        .child(
            div()
                .text_color(rgb(tokens::STATUS_BAR_FG))
                .child(count.to_string()),
        )
}
