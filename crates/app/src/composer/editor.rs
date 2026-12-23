// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 多行输入编辑器：受控视觉区域与按键到草稿模型的动作映射。
//!
//! 对应 Electron 侧 `packages/app/src/composer/editor/editor.tsx` 与
//! `editor/interaction.ts` 里的输入部分；宿主管住焦点、鼠标与键盘事件。

use std::ops::Range;

use gpui::{
    DispatchPhase, Div, ElementInputHandler, Entity, FocusHandle, KeyDownEvent, MouseMoveEvent,
    MouseUpEvent, Stateful, WeakEntity, Window, canvas, prelude::*,
};

use crate::composer::view::editor::{EditorGeometry, EditorView};
use theme::Theme;

use super::Screen;
use super::model::Draft;

pub(super) use crate::composer::view::editor::{LINE_HEIGHT, TEXT_SIZE};

/// 编辑器按键处理后交给宿主的动作。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditorAction {
    /// 草稿已被修改。
    Edited,
    /// 提交当前草稿。
    Submit,
    /// 上翻草稿历史。
    HistoryPrevious,
    /// 下翻草稿历史。
    HistoryNext,
    /// 接受建议补全。
    AcceptSuggestion,
    /// 关闭建议补全。
    Dismiss,
    /// 与编辑器无关的按键。
    Unhandled,
}

/// 把 GPUI 按键映射为草稿编辑或宿主动作。
pub fn handle_key(draft: &mut Draft, event: &KeyDownEvent) -> EditorAction {
    let modifiers = event.keystroke.modifiers;
    let key = event.keystroke.key.as_str();
    let command = modifiers.control || modifiers.platform;

    if command {
        if key == "a" {
            draft.select_all();
            return EditorAction::Edited;
        }
        return EditorAction::Unhandled;
    }

    match key {
        "enter" | "return" if modifiers.shift => {
            draft.insert("\n");
            return EditorAction::Edited;
        }
        "enter" | "return" => return EditorAction::Submit,
        "backspace" => {
            return if draft.backspace() {
                EditorAction::Edited
            } else {
                EditorAction::Unhandled
            };
        }
        "delete" => {
            return if draft.delete() {
                EditorAction::Edited
            } else {
                EditorAction::Unhandled
            };
        }
        "left" => draft.move_left(modifiers.shift),
        "right" => draft.move_right(modifiers.shift),
        "home" => draft.move_home(modifiers.shift),
        "end" => draft.move_end(modifiers.shift),
        "up" => {
            if draft.move_up(modifiers.shift) {
                return EditorAction::Edited;
            }
            return if modifiers.shift {
                EditorAction::Unhandled
            } else {
                EditorAction::HistoryPrevious
            };
        }
        "down" => {
            if draft.move_down(modifiers.shift) {
                return EditorAction::Edited;
            }
            return if modifiers.shift {
                EditorAction::Unhandled
            } else {
                EditorAction::HistoryNext
            };
        }
        "tab" => return EditorAction::AcceptSuggestion,
        "escape" => return EditorAction::Dismiss,
        "space" => draft.insert(" "),
        _ => {
            if let Some(text) = typed_text(event) {
                draft.insert(&text);
            } else {
                return EditorAction::Unhandled;
            }
        }
    }
    EditorAction::Edited
}

fn typed_text(event: &KeyDownEvent) -> Option<String> {
    if let Some(key_char) = &event.keystroke.key_char {
        let normalized = key_char.replace("\r\n", "\n").replace('\r', "\n");
        return normalized
            .chars()
            .any(|ch| !ch.is_control() || ch == '\n')
            .then_some(normalized);
    }
    let key = event.keystroke.key.as_str();
    let mut chars = key.chars();
    match (chars.next(), chars.next()) {
        (Some(ch), None) if !ch.is_control() => Some(ch.to_string()),
        _ => None,
    }
}

/// 渲染受控编辑器；焦点、鼠标与键盘事件由宿主挂到返回元素上。
/// 文本区域额外铺一层 input canvas，把系统输入法接到 `view` 的
/// `EntityInputHandler` 实现上（候选窗定位依赖它的 bounds）。
pub fn render(
    theme: &Theme,
    draft: &Draft,
    marked: Option<Range<usize>>,
    placeholder: &str,
    focused: bool,
    focus_handle: &FocusHandle,
    geometry: &EditorGeometry,
    view: Entity<Screen>,
) -> Stateful<Div> {
    let focus_handle = focus_handle.clone();
    let weak = view.downgrade();
    let input_layer = canvas(
        |_, _, _| {},
        move |bounds, _, window, cx| {
            window.handle_input(
                &focus_handle,
                ElementInputHandler::new(bounds, view.clone()),
                cx,
            );
            register_mouse_tracking(weak.clone(), window);
        },
    )
    .size_full();
    let editor = EditorView {
        text: draft.text(),
        cursor: focused.then(|| draft.cursor()),
        selection: draft.selection_range(),
        marked,
        placeholder,
        focused,
    };

    crate::composer::view::editor::render(
        theme,
        &editor,
        geometry,
        crate::composer::view::editor::input_layer(input_layer),
    )
}

fn register_mouse_tracking(weak: WeakEntity<Screen>, window: &mut Window) {
    let drag_weak = weak.clone();
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble {
            return;
        }
        let _ = drag_weak.update(cx, |screen, cx| {
            screen.drag_selection(event, window, cx);
        });
    });
    window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
        if phase != DispatchPhase::Bubble {
            return;
        }
        let _ = weak.update(cx, |screen, _| {
            screen.end_selection(event);
        });
    });
}
