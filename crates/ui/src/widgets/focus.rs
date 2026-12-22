// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 鼠标按下时转移焦点的公共辅助。

use gpui::{App, Window};

/// 点击非输入控件或空白区域时清除当前焦点，让输入框归还光标与焦点环。
///
/// 点击可聚焦元素时，元素自身的 `track_focus` 会在冒泡阶段先聚焦并
/// `prevent_default`，这里的检查因此不会误清掉刚建立或本应保留的焦点。
/// 调用方应把它放在会阻止事件继续传播或会设置新焦点的回调之前执行。
pub fn blur_on_press(window: &mut Window, cx: &mut App) {
    if !window.default_prevented() {
        window.blur(cx);
    }
}
