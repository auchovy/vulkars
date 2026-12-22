// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 设置页单行文本输入框与逐键编辑辅助。

use gpui::{App, Div, FocusHandle, KeyDownEvent, Stateful, Window, div, prelude::*, px};

use theme::Theme;

/// 单行输入框的只读视图。
pub struct TextInputView<'a> {
    pub id: &'static str,
    pub value: &'a str,
    pub placeholder: &'a str,
    pub focus: &'a FocusHandle,
    /// 以圆点遮盖已输入的内容；占位符仍正常显示。
    pub masked: bool,
    pub invalid: bool,
}

/// 渲染单行输入框；点击时聚焦，按键交给调用方。
pub fn render_text_input(
    theme: &Theme,
    view: &TextInputView<'_>,
    on_key: impl Fn(&KeyDownEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let focus_for_click = view.focus.clone();
    let display = if view.value.is_empty() {
        view.placeholder.to_owned()
    } else if view.masked {
        "•".repeat(view.value.chars().count())
    } else {
        view.value.to_owned()
    };

    div()
        .id(view.id)
        .h(px(32.))
        .w_full()
        .flex()
        .items_center()
        .px(px(10.))
        .rounded(theme.layout.menu_item_radius)
        .border_1()
        .border_color(if view.invalid {
            theme.colors.danger
        } else {
            theme.colors.hairline
        })
        .bg(theme.colors.main_bg)
        .text_size(px(13.))
        .text_color(if view.value.is_empty() {
            theme.colors.text_muted
        } else {
            theme.colors.text_base
        })
        .track_focus(view.focus)
        .on_key_down(on_key)
        .on_click(move |_, window, cx| {
            window.focus(&focus_for_click, cx);
        })
        .child(display)
}

/// 普通文本输入：退格删除末字符，可打印字符追加；Escape 留给调用方。
pub fn apply_text_edit(target: &mut String, event: &KeyDownEvent) -> bool {
    edit(target, event, false)
}

/// 搜索框输入：Escape 清空。
pub fn apply_search_edit(target: &mut String, event: &KeyDownEvent) -> bool {
    edit(target, event, true)
}

fn edit(target: &mut String, event: &KeyDownEvent, clear_on_escape: bool) -> bool {
    let key = event.keystroke.key.to_lowercase();

    if key == "backspace" {
        return target.pop().is_some();
    }

    if key == "escape" {
        if !clear_on_escape || target.is_empty() {
            return false;
        }
        target.clear();
        return true;
    }

    if let Some(ch) = event.keystroke.key_char.as_deref() {
        if !ch.is_empty() && !ch.chars().any(|c| c.is_control()) {
            target.push_str(ch);
            return true;
        }
    }

    false
}
