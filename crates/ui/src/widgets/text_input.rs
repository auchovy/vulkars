// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 单行文本输入组件：外观壳、聚焦描边、文本光标、选区与系统输入法输入层。
//!
//! 文本内容由宿主实体实现 [`EntityInputHandler`] 维护；本模块负责在
//! 绘制阶段注册输入法处理器、绘制光标与选区，并提供单行编辑状态与按键分发。

use std::ops::Range;

use gpui::{
    App, Bounds, ClipboardItem, Div, Element, ElementId, ElementInputHandler, Entity,
    EntityInputHandler, FocusHandle, GlobalElementId, HighlightStyle, Hsla, InspectorElementId,
    KeyDownEvent, LayoutId, Pixels, SharedString, Stateful, StyledText, UTF16Selection,
    UnderlineStyle, Window, canvas, combine_highlights, div, fill, point, prelude::*, px, size,
};

use theme::{Theme, ui_rem};

use crate::icons::Icon;

const CARET_WIDTH: f32 = 1.5;
const CARET_HEIGHT: f32 = 16.;
/// 输入法组合文字下划线的粗细。
const MARKED_UNDERLINE_THICKNESS: f32 = 1.;

/// 单行输入框的只读视图。
pub struct TextInputView<'a> {
    pub id: &'static str,
    pub value: &'a str,
    pub placeholder: &'a str,
    pub focus: &'a FocusHandle,
    /// 以圆点遮盖已输入的内容；占位符仍正常显示。
    pub masked: bool,
    pub invalid: bool,
    /// 与 `value` 对应的光标、选区与输入法组合状态。
    pub state: &'a TextInputState,
}

/// 单行输入的光标、选区与输入法组合范围；索引均按 Unicode 标量计。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TextInputState {
    cursor: usize,
    anchor: usize,
    marked: Option<Range<usize>>,
}

impl TextInputState {
    /// 把光标放在文本末尾，用作首次聚焦时的初始位置。
    pub fn at_end(char_count: usize) -> Self {
        Self {
            cursor: char_count,
            anchor: char_count,
            marked: None,
        }
    }

    pub fn cursor(&self) -> usize {
        self.cursor
    }

    pub fn anchor(&self) -> usize {
        self.anchor
    }

    /// 非空选区的字符范围；没有选区时为 `None`。
    pub fn selection_range(&self) -> Option<Range<usize>> {
        let (start, end) = if self.anchor <= self.cursor {
            (self.anchor, self.cursor)
        } else {
            (self.cursor, self.anchor)
        };
        (start != end).then_some(start..end)
    }

    /// 选区方向：插入点在锚点之前时反向选中。
    pub fn selection_reversed(&self) -> bool {
        self.anchor > self.cursor
    }

    /// 输入法组合范围；没有组合输入时为 `None`。
    pub fn marked_range(&self) -> Option<Range<usize>> {
        self.marked.clone()
    }

    /// 把光标、锚点与组合范围限制在 `char_count` 之内。
    pub fn clamped(mut self, char_count: usize) -> Self {
        self.cursor = self.cursor.min(char_count);
        self.anchor = self.anchor.min(char_count);
        self.marked = self
            .marked
            .take()
            .map(|range| {
                let start = range.start.min(char_count);
                let end = range.end.min(char_count).max(start);
                start..end
            })
            .filter(|range| !range.is_empty());
        self
    }

    pub fn set_cursor(&mut self, cursor: usize) {
        self.cursor = cursor;
        self.anchor = cursor;
    }

    /// 设置锚点与光标；两者不同即形成选区。
    pub fn set_selection(&mut self, anchor: usize, cursor: usize) {
        self.anchor = anchor;
        self.cursor = cursor;
    }

    pub fn select_all(&mut self, char_count: usize) {
        self.anchor = 0;
        self.cursor = char_count;
        self.marked = None;
    }

    pub fn set_marked(&mut self, range: Option<Range<usize>>) {
        self.marked = range.filter(|range| !range.is_empty());
    }

    pub fn unmark(&mut self) {
        self.marked = None;
    }

    /// 应用一次输入法或替换请求：优先用平台传入的 UTF-16 范围，其次当前组合范围，
    /// 最后退回选区或光标位置；`mark` 为真时记录新插入文字为组合范围。
    pub fn apply_replacement(
        &mut self,
        target: &mut String,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        selected_utf16: Option<Range<usize>>,
        mark: bool,
    ) -> bool {
        let total = target.chars().count();
        let marked = self
            .marked_range()
            .map(|range| char_range_to_utf16(target, &range));
        let fallback = self.selection_range().unwrap_or_else(|| {
            let cursor = self.cursor().min(total);
            cursor..cursor
        });
        let range = match range_utf16.or(marked) {
            Some(range) => utf16_to_char_range(target, &range),
            None => fallback,
        };
        let start = range.start.min(total);
        let end = range.end.min(total).max(start);
        let changed = self.replace_range(target, start, end, new_text);
        let inserted = self.cursor().saturating_sub(start);
        if mark {
            self.set_marked(Some(start..start + inserted));
        }
        if let Some(selected) = selected_utf16 {
            let inserted_text: String = target.chars().skip(start).take(inserted).collect();
            let sel_start = start + utf16_to_char(&inserted_text, selected.start);
            let sel_end = start + utf16_to_char(&inserted_text, selected.end);
            self.set_selection(sel_start.min(sel_end), sel_start.max(sel_end));
        }
        changed
    }

    pub fn move_left(&mut self, extend: bool, char_count: usize) {
        self.marked = None;
        if !extend && let Some(range) = self.selection_range() {
            self.set_cursor(range.start);
            return;
        }
        self.move_to(self.cursor.saturating_sub(1), extend, char_count);
    }

    pub fn move_right(&mut self, extend: bool, char_count: usize) {
        self.marked = None;
        if !extend && let Some(range) = self.selection_range() {
            self.set_cursor(range.end);
            return;
        }
        self.move_to(self.cursor + 1, extend, char_count);
    }

    pub fn move_home(&mut self, extend: bool, char_count: usize) {
        self.marked = None;
        self.move_to(0, extend, char_count);
    }

    pub fn move_end(&mut self, extend: bool, char_count: usize) {
        self.marked = None;
        self.move_to(char_count, extend, char_count);
    }

    pub fn move_word_left(&mut self, extend: bool, target: &str) {
        self.marked = None;
        let chars: Vec<char> = target.chars().collect();
        let count = chars.len();
        if !extend && let Some(range) = self.selection_range() {
            self.set_cursor(range.start);
            return;
        }
        let index = word_left_index(&chars, self.cursor.min(count));
        self.move_to(index, extend, count);
    }

    pub fn move_word_right(&mut self, extend: bool, target: &str) {
        self.marked = None;
        let chars: Vec<char> = target.chars().collect();
        let count = chars.len();
        if !extend && let Some(range) = self.selection_range() {
            self.set_cursor(range.end);
            return;
        }
        let index = word_right_index(&chars, self.cursor.min(count));
        self.move_to(index, extend, count);
    }

    /// 在光标处插入文本；有选区或组合范围时先替换它。
    pub fn insert(&mut self, target: &mut String, value: &str) -> bool {
        let range = self.replace_target_range(target);
        self.replace_range(target, range.start, range.end, value)
    }

    /// 用单行化后的 `value` 替换 `[start, end)`，并把光标放到插入内容末尾。
    pub fn replace_range(
        &mut self,
        target: &mut String,
        start: usize,
        end: usize,
        value: &str,
    ) -> bool {
        let count = target.chars().count();
        let start = start.min(count);
        let end = end.min(count).max(start);
        let normalized = normalize_single_line(value);
        let byte_start = byte_index_for_char(target, start);
        let byte_end = byte_index_for_char(target, end);
        let changed = target[byte_start..byte_end] != normalized;
        if changed {
            target.replace_range(byte_start..byte_end, &normalized);
        }
        let cursor = start + normalized.chars().count();
        self.set_cursor(cursor);
        self.marked = None;
        changed
    }

    pub fn backspace(&mut self, target: &mut String) -> bool {
        let range = self.replace_target_range(target);
        if range.start != range.end {
            return self.replace_range(target, range.start, range.end, "");
        }
        if self.cursor == 0 {
            self.marked = None;
            return false;
        }
        let cursor = self.cursor.min(target.chars().count());
        if cursor == 0 {
            return false;
        }
        self.replace_range(target, cursor - 1, cursor, "")
    }

    pub fn delete(&mut self, target: &mut String) -> bool {
        let range = self.replace_target_range(target);
        if range.start != range.end {
            return self.replace_range(target, range.start, range.end, "");
        }
        let count = target.chars().count();
        let cursor = self.cursor.min(count);
        if cursor >= count {
            self.marked = None;
            return false;
        }
        self.replace_range(target, cursor, cursor + 1, "")
    }

    fn replace_target_range(&self, target: &str) -> Range<usize> {
        let count = target.chars().count();
        if let Some(range) = self.marked_range() {
            return range;
        }
        if let Some(range) = self.selection_range() {
            return range;
        }
        let cursor = self.cursor.min(count);
        cursor..cursor
    }

    fn move_to(&mut self, target: usize, extend: bool, char_count: usize) {
        let target = target.min(char_count);
        self.cursor = target;
        if extend {
            self.anchor = self.anchor.min(char_count);
        } else {
            self.anchor = target;
        }
    }
}

/// 单行按键处理的消费结果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextInputKey {
    /// 未处理，交给调用方（例如 Enter、Escape）。
    Ignored,
    /// 已消费但文本未改变（移动光标、选区或复制等）。
    Handled,
    /// 已消费且文本已改变。
    Edited,
}

#[derive(Clone, Copy)]
enum InputLook {
    Form,
    Search,
}

/// 渲染表单单行输入框；点击聚焦，按键回调返回 true 表示事件已消费。
pub fn text_input<V: EntityInputHandler>(
    theme: &Theme,
    view: &TextInputView<'_>,
    entity: Entity<V>,
    on_key: impl Fn(&KeyDownEvent, &mut Window, &mut App) -> bool + 'static,
) -> Stateful<Div> {
    render_input(theme, view, entity, on_key, InputLook::Form)
}

/// 渲染带搜索图标的单行输入框；输入契约与 [`text_input`] 相同。
pub fn search_text_input<V: EntityInputHandler>(
    theme: &Theme,
    view: &TextInputView<'_>,
    entity: Entity<V>,
    on_key: impl Fn(&KeyDownEvent, &mut Window, &mut App) -> bool + 'static,
) -> Stateful<Div> {
    render_input(theme, view, entity, on_key, InputLook::Search)
}

fn render_input<V: EntityInputHandler>(
    theme: &Theme,
    view: &TextInputView<'_>,
    entity: Entity<V>,
    on_key: impl Fn(&KeyDownEvent, &mut Window, &mut App) -> bool + 'static,
    look: InputLook,
) -> Stateful<Div> {
    let colors = theme.colors;
    let focus_handle = view.focus.clone();
    let focus_for_click = focus_handle.clone();
    let focus_for_input = focus_handle.clone();
    let key_entity = entity.clone();
    let input_entity = entity;
    let empty = view.value.is_empty();
    let display: SharedString = if empty {
        view.placeholder.to_owned()
    } else if view.masked {
        "•".repeat(view.value.chars().count())
    } else {
        view.value.to_owned()
    }
    .into();
    let selection = if empty {
        None
    } else {
        view.state.selection_range()
    };
    let marked = if empty {
        None
    } else {
        view.state.marked_range()
    };
    let highlights = input_highlights(&display, selection, marked, colors.text_selection.into());
    let text_view = InputText {
        styled: StyledText::new(display.clone()).with_highlights(highlights),
        text: display,
        empty,
        cursor: view.state.cursor(),
        focus: focus_handle.clone(),
        caret_color: colors.system_accent.into(),
    };
    let border = if view.invalid {
        colors.danger
    } else {
        colors.hairline
    };
    let focus_border = if view.invalid {
        colors.danger
    } else {
        colors.accent
    };
    let text_color = if view.value.is_empty() {
        colors.text_muted
    } else {
        colors.text_base
    };
    let (height, background, gap) = match look {
        InputLook::Form => (px(32.), colors.main_bg, px(0.)),
        InputLook::Search => (px(34.), colors.raised_bg, px(8.)),
    };
    let input_layer = div().absolute().inset_0().child(
        canvas(
            |_, _, _| {},
            move |bounds, _, window, cx| {
                window.handle_input(
                    &focus_for_input,
                    ElementInputHandler::new(bounds, input_entity.clone()),
                    cx,
                );
            },
        )
        .size_full(),
    );

    let mut field = div()
        .id(view.id)
        .relative()
        .h(height)
        .w_full()
        .flex()
        .items_center()
        .gap(gap)
        .px(px(10.))
        .rounded(theme.layout.menu_item_radius)
        .border_1()
        .border_color(border)
        .bg(background)
        .text_size(ui_rem(13.))
        .line_height(ui_rem(20.))
        .text_color(text_color)
        .cursor_text()
        .track_focus(&focus_handle)
        .focus(move |style| style.border_color(focus_border))
        .on_click(move |_, window, cx| {
            window.focus(&focus_for_click, cx);
        })
        .on_key_down(move |event, window, cx| {
            if !on_key(event, window, cx) {
                return;
            }
            cx.stop_propagation();
            key_entity.update(cx, |view, cx| {
                view.unmark_text(window, cx);
            });
        });
    if matches!(look, InputLook::Search) {
        field = field.child(Icon::NewMagnifyingGlass.view(14., colors.text_muted));
    }
    field
        .child(
            div()
                .min_w(px(0.))
                .flex_1()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(text_view),
        )
        .child(input_layer)
}

/// 输入法组合文字的样式：在文字下方加一条细下划线。
pub fn marked_underline_highlight() -> HighlightStyle {
    HighlightStyle {
        underline: Some(UnderlineStyle {
            thickness: px(MARKED_UNDERLINE_THICKNESS),
            color: None,
            wavy: false,
        }),
        ..Default::default()
    }
}

/// 把按字符计的范围换算为按字节计的范围；空范围返回 `None`。
pub fn char_range_bytes(text: &str, range: Range<usize>) -> Option<Range<usize>> {
    let start = byte_index_for_char(text, range.start);
    let end = byte_index_for_char(text, range.end).max(start);
    (start < end).then_some(start..end)
}

/// 合并选区底色与输入法组合下划线；两者重叠时保留同一段的全部样式。
fn input_highlights(
    text: &str,
    selection: Option<Range<usize>>,
    marked: Option<Range<usize>>,
    selection_color: Hsla,
) -> Vec<(Range<usize>, HighlightStyle)> {
    let selection = selection
        .and_then(|range| char_range_bytes(text, range))
        .map(|range| {
            (
                range,
                HighlightStyle {
                    background_color: Some(selection_color),
                    ..Default::default()
                },
            )
        });
    let marked = marked
        .and_then(|range| char_range_bytes(text, range))
        .map(|range| (range, marked_underline_highlight()));
    combine_highlights(selection, marked).collect()
}

/// 单行文本、选区与插入光标的绘制元素。
struct InputText {
    styled: StyledText,
    text: SharedString,
    empty: bool,
    cursor: usize,
    focus: FocusHandle,
    caret_color: Hsla,
}

impl Element for InputText {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        self.styled.request_layout(None, inspector_id, window, cx)
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        state: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        self.styled
            .prepaint(None, inspector_id, bounds, state, window, cx);
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _state: &mut Self::RequestLayoutState,
        _prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let layout = self.styled.layout().clone();
        let _ = layout.paint_background(window, cx);
        let _ = layout.paint_foreground(window, cx);
        if !self.focus.is_focused(window) {
            return;
        }
        let caret_x = if self.empty {
            bounds.origin.x
        } else {
            let byte = byte_index_for_char(&self.text, self.cursor);
            layout
                .position_for_index(byte)
                .map_or(bounds.origin.x, |origin| origin.x)
        };
        let caret_x = caret_x
            .min(bounds.right() - px(CARET_WIDTH))
            .max(bounds.left());
        let caret_y = bounds.origin.y + (bounds.size.height - px(CARET_HEIGHT)) / 2.;
        let caret = Bounds {
            origin: point(caret_x, caret_y),
            size: size(px(CARET_WIDTH), px(CARET_HEIGHT)),
        };
        window.paint_quad(fill(caret, self.caret_color));
    }
}

/// 处理单行输入的编辑按键：全选、复制、剪切、粘贴、光标移动、选区与删除。
///
/// 普通可打印字符按 `key_char` 插入；Escape 与 Enter 留给调用方处理。
pub fn handle_text_input_key(
    target: &mut String,
    state: &mut TextInputState,
    event: &KeyDownEvent,
    cx: &App,
) -> TextInputKey {
    let key = event.keystroke.key.to_lowercase();
    let modifiers = event.keystroke.modifiers;
    let command = (modifiers.control || modifiers.platform) && !modifiers.alt;

    if command {
        return match key.as_str() {
            "a" => {
                state.select_all(target.chars().count());
                TextInputKey::Handled
            }
            "c" => {
                copy_selection(target, state, cx);
                TextInputKey::Handled
            }
            "x" => cut_selection(target, state, cx),
            "v" => paste_clipboard(target, state, cx),
            "left" => {
                state.move_word_left(modifiers.shift, target);
                TextInputKey::Handled
            }
            "right" => {
                state.move_word_right(modifiers.shift, target);
                TextInputKey::Handled
            }
            _ => TextInputKey::Ignored,
        };
    }

    if key == "escape" || key == "enter" {
        return TextInputKey::Ignored;
    }

    let extend = modifiers.shift;
    let char_count = target.chars().count();
    match key.as_str() {
        "left" => {
            state.move_left(extend, char_count);
            return TextInputKey::Handled;
        }
        "right" => {
            state.move_right(extend, char_count);
            return TextInputKey::Handled;
        }
        "home" => {
            state.move_home(extend, char_count);
            return TextInputKey::Handled;
        }
        "end" => {
            state.move_end(extend, char_count);
            return TextInputKey::Handled;
        }
        "backspace" => {
            return edited_or_handled(state.backspace(target));
        }
        "delete" => {
            return edited_or_handled(state.delete(target));
        }
        _ => {}
    }

    if modifiers.control || modifiers.platform || modifiers.alt {
        return TextInputKey::Ignored;
    }

    if let Some(ch) = event.keystroke.key_char.as_deref() {
        if !ch.is_empty() && !ch.chars().any(char::is_control) {
            return edited_or_handled(state.insert(target, ch));
        }
    }
    if key == "space" {
        return edited_or_handled(state.insert(target, " "));
    }
    TextInputKey::Ignored
}

fn edited_or_handled(changed: bool) -> TextInputKey {
    if changed {
        TextInputKey::Edited
    } else {
        TextInputKey::Handled
    }
}

fn copy_selection(target: &str, state: &TextInputState, cx: &App) {
    let Some(range) = state.selection_range() else {
        return;
    };
    let text = chars_in_range(target, &range);
    if !text.is_empty() {
        cx.write_to_clipboard(ClipboardItem::new_string(text));
    }
}

fn cut_selection(target: &mut String, state: &mut TextInputState, cx: &App) -> TextInputKey {
    let Some(range) = state.selection_range() else {
        return TextInputKey::Handled;
    };
    let text = chars_in_range(target, &range);
    if !text.is_empty() {
        cx.write_to_clipboard(ClipboardItem::new_string(text));
    }
    edited_or_handled(state.replace_range(target, range.start, range.end, ""))
}

fn paste_clipboard(target: &mut String, state: &mut TextInputState, cx: &App) -> TextInputKey {
    let Some(item) = cx.read_from_clipboard() else {
        return TextInputKey::Handled;
    };
    let Some(text) = item.text() else {
        return TextInputKey::Handled;
    };
    if text.is_empty() {
        return TextInputKey::Handled;
    }
    let range = state.replace_target_range(target);
    edited_or_handled(state.replace_range(target, range.start, range.end, &text))
}

fn chars_in_range(target: &str, range: &Range<usize>) -> String {
    target
        .chars()
        .skip(range.start)
        .take(range.end.saturating_sub(range.start))
        .collect()
}

fn normalize_single_line(value: &str) -> String {
    value.replace("\r\n", " ").replace(['\r', '\n'], " ")
}

fn is_word_char(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

fn word_left_index(chars: &[char], from: usize) -> usize {
    let mut index = from.min(chars.len());
    while index > 0 && !is_word_char(chars[index - 1]) {
        index -= 1;
    }
    while index > 0 && is_word_char(chars[index - 1]) {
        index -= 1;
    }
    index
}

fn word_right_index(chars: &[char], from: usize) -> usize {
    let len = chars.len();
    let mut index = from.min(len);
    while index < len && is_word_char(chars[index]) {
        index += 1;
    }
    while index < len && !is_word_char(chars[index]) {
        index += 1;
    }
    index
}

fn byte_index_for_char(text: &str, char_index: usize) -> usize {
    text.char_indices()
        .nth(char_index)
        .map_or(text.len(), |(byte, _)| byte)
}

/// 把字符索引换算为 UTF-16 码元索引。
pub fn char_to_utf16(text: &str, char_index: usize) -> usize {
    text.chars().take(char_index).map(char::len_utf16).sum()
}

/// 把 UTF-16 码元索引换算为字符索引。
pub fn utf16_to_char(text: &str, utf16_index: usize) -> usize {
    let mut units = 0;
    for (char_index, ch) in text.chars().enumerate() {
        if units >= utf16_index {
            return char_index;
        }
        units += ch.len_utf16();
    }
    text.chars().count()
}

/// 把 UTF-16 范围换算为字符范围。
pub fn utf16_to_char_range(text: &str, range: &Range<usize>) -> Range<usize> {
    let start = utf16_to_char(text, range.start);
    let end = utf16_to_char(text, range.end);
    start..end.max(start)
}

/// 把字符范围换算为 UTF-16 范围。
pub fn char_range_to_utf16(text: &str, range: &Range<usize>) -> Range<usize> {
    let count = text.chars().count();
    let start = range.start.min(count);
    let end = range.end.min(count).max(start);
    char_to_utf16(text, start)..char_to_utf16(text, end)
}

/// 读取输入法请求的 UTF-16 文本范围，并回填实际范围。
pub fn utf16_text_for_range(
    text: &str,
    range_utf16: Range<usize>,
    actual_range: &mut Option<Range<usize>>,
) -> String {
    let range = utf16_to_char_range(text, &range_utf16);
    actual_range.replace(char_range_to_utf16(text, &range));
    text.chars()
        .skip(range.start)
        .take(range.end.saturating_sub(range.start))
        .collect()
}

/// 当前选区在 UTF-16 下的范围与方向。
pub fn utf16_selection(text: &str, state: &TextInputState) -> UTF16Selection {
    let cursor = state.cursor();
    let range = state.selection_range().unwrap_or(cursor..cursor);
    UTF16Selection {
        range: char_range_to_utf16(text, &range),
        reversed: state.selection_reversed(),
    }
}

/// 组合输入范围在 UTF-16 下的表示。
pub fn marked_utf16_range(text: &str, state: &TextInputState) -> Option<Range<usize>> {
    let range = state.marked_range()?;
    let range = char_range_to_utf16(text, &range);
    (!range.is_empty()).then_some(range)
}

/// 把 UTF-16 选区写回输入状态，并把结果限制在文本长度内。
pub fn select_utf16_range(
    text: &str,
    state: &TextInputState,
    range_utf16: Range<usize>,
) -> TextInputState {
    let range = utf16_to_char_range(text, &range_utf16);
    let mut state = state.clone();
    state.set_selection(range.start, range.end);
    state.clamped(text.chars().count())
}
