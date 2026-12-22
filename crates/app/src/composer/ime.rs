// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! GPUI 输入法（IME）接入：把系统输入法的 UTF-16 编辑请求映射到 [`Draft`]
//! 的 Unicode 标量偏移模型，并提供候选窗定位所需的文本几何。

use std::ops::Range;

use gpui::{
    Bounds, ClipboardItem, Context, EntityInputHandler, Font, Pixels, Point, SharedString, TextRun,
    UTF16Selection, Window, hsla, point, px,
};

use super::Screen;
use super::editor::{LINE_HEIGHT, TEXT_SIZE};

fn char_to_utf16(text: &str, char_index: usize) -> usize {
    text.chars().take(char_index).map(char::len_utf16).sum()
}

fn utf16_to_char(text: &str, utf16_index: usize) -> usize {
    let mut units = 0;
    for (char_index, ch) in text.chars().enumerate() {
        if units >= utf16_index {
            return char_index;
        }
        units += ch.len_utf16();
    }
    text.chars().count()
}

fn utf16_to_char_range(text: &str, range: &Range<usize>) -> Range<usize> {
    let start = utf16_to_char(text, range.start);
    let end = utf16_to_char(text, range.end);
    start..end.max(start)
}

fn char_range_to_utf16(text: &str, range: &Range<usize>) -> Range<usize> {
    let count = text.chars().count();
    let start = range.start.min(count);
    let end = range.end.min(count).max(start);
    char_to_utf16(text, start)..char_to_utf16(text, end)
}

/// 解析 IME 替换范围：优先用平台传入的 UTF-16 范围，其次用当前组合范围，
/// 都没有时退回调用方给的字符范围。
fn ime_replace_range(
    text: &str,
    range_utf16: Option<Range<usize>>,
    marked_range_utf16: Option<Range<usize>>,
    fallback: Range<usize>,
) -> Range<usize> {
    match range_utf16.or(marked_range_utf16) {
        Some(range) => utf16_to_char_range(text, &range),
        None => fallback,
    }
}

/// 插入完成后，把插入字符区间换算回 UTF-16 组合范围。
fn marked_range_utf16(
    text: &str,
    start: usize,
    count: usize,
    mark: bool,
) -> Option<Range<usize>> {
    (mark && count > 0).then(|| char_to_utf16(text, start)..char_to_utf16(text, start + count))
}

fn byte_index_for_char(text: &str, char_index: usize) -> usize {
    text.char_indices()
        .nth(char_index)
        .map_or(text.len(), |(byte, _)| byte)
}

/// 返回目标字符偏移所在的行号、行首字符与行尾（不含换行符）。
fn line_at_char(text: &str, target: usize) -> (usize, usize, usize) {
    let mut line_index = 0;
    let mut line_start = 0;
    for (index, ch) in text.chars().enumerate() {
        if ch == '\n' {
            if index >= target {
                return (line_index, line_start, index);
            }
            line_index += 1;
            line_start = index + 1;
        }
    }
    (line_index, line_start, text.chars().count())
}

fn shape_line(window: &Window, line: &str) -> gpui::ShapedLine {
    let run = TextRun {
        len: line.len(),
        font: Font::default(),
        color: hsla(0., 0., 0., 1.),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    window.text_system().shape_line(
        SharedString::from(line.to_owned()),
        px(TEXT_SIZE),
        std::slice::from_ref(&run),
        None,
    )
}

impl Screen {
    /// 当前输入法焦点是否落在模型搜索框。
    fn model_search_ime_focused(&self, window: &Window) -> bool {
        self.model_search_focus.is_focused(window)
    }

    /// 把 IME 的替换请求写入模型搜索词；`mark` 为真时记录组合文本范围。
    fn replace_search_ime_text(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        mark: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let text = self.model_search_query.clone();
        let total = text.chars().count();
        let range = ime_replace_range(
            &text,
            range_utf16,
            self.model_search_marked_range.clone(),
            total..total,
        );
        let start = range.start.min(total);
        let end = range.end.min(total).max(start);
        let mut updated = text;
        let byte_start = byte_index_for_char(&updated, start);
        let byte_end = byte_index_for_char(&updated, end);
        updated.replace_range(byte_start..byte_end, new_text);
        let inserted_chars = new_text.chars().count();
        self.model_search_marked_range =
            marked_range_utf16(&updated, start, inserted_chars, mark);
        self.model_search_query = updated;
        self.reset_model_active();
        self.scroll_model_list_top();
        window.notify_text_input_changed(&self.model_search_focus);
        window.notify_text_selection_changed(&self.model_search_focus);
        cx.notify();
    }

    /// 把 IME 的替换请求写入草稿；`mark` 为真时记录组合文本范围。
    fn replace_ime_text(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        new_selected_range_utf16: Option<Range<usize>>,
        mark: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let text = self.draft.text().to_owned();
        let fallback = self.draft.selection_range().unwrap_or_else(|| {
            let cursor = self.draft.cursor();
            cursor..cursor
        });
        let range = ime_replace_range(&text, range_utf16, self.marked_range.clone(), fallback);
        let old_char_count = self.draft.char_count();
        if !self.draft.replace_range(range.start, range.end, new_text) {
            return;
        }

        let updated = self.draft.text().to_owned();
        let inserted_chars = self.draft.char_count() + (range.end - range.start) - old_char_count;
        let inserted_start = range.start;
        self.marked_range = marked_range_utf16(&updated, inserted_start, inserted_chars, mark);

        if let Some(selected) = new_selected_range_utf16 {
            let inserted: String = updated
                .chars()
                .skip(inserted_start)
                .take(inserted_chars)
                .collect();
            let start = inserted_start + utf16_to_char(&inserted, selected.start);
            let end = inserted_start + utf16_to_char(&inserted, selected.end);
            self.draft.set_selection(start.min(end), start.max(end));
        }

        if self.marked_range.is_none() {
            self.sync_suggestions();
        }
        window.notify_text_input_changed(&self.focus_handle);
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }
}

impl EntityInputHandler for Screen {
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        actual_range: &mut Option<Range<usize>>,
        window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        let text = if self.model_search_ime_focused(window) {
            self.model_search_query.as_str()
        } else {
            self.draft.text()
        };
        let range = utf16_to_char_range(text, &range_utf16);
        actual_range.replace(char_range_to_utf16(text, &range));
        Some(
            text.chars()
                .skip(range.start)
                .take(range.end - range.start)
                .collect(),
        )
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        if self.model_search_ime_focused(window) {
            let end = self.model_search_query.encode_utf16().count();
            return Some(UTF16Selection {
                range: end..end,
                reversed: false,
            });
        }
        let text = self.draft.text();
        let cursor = self.draft.cursor();
        let range = self.draft.selection_range().unwrap_or(cursor..cursor);
        Some(UTF16Selection {
            range: char_range_to_utf16(text, &range),
            reversed: self.draft.selection_reversed(),
        })
    }

    fn marked_text_range(
        &self,
        window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Range<usize>> {
        let search_focused = self.model_search_ime_focused(window);
        let text = if search_focused {
            self.model_search_query.as_str()
        } else {
            self.draft.text()
        };
        let marked = if search_focused {
            self.model_search_marked_range.as_ref()
        } else {
            self.marked_range.as_ref()
        };
        marked
            .map(|range| char_range_to_utf16(text, &utf16_to_char_range(text, range)))
            .filter(|range| !range.is_empty())
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.model_search_ime_focused(window) {
            self.model_search_marked_range = None;
            window.notify_text_input_changed(&self.model_search_focus);
        } else {
            self.marked_range = None;
            window.notify_text_input_changed(&self.focus_handle);
        }
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.model_search_ime_focused(window) {
            self.replace_search_ime_text(range_utf16, new_text, false, window, cx);
        } else {
            self.replace_ime_text(range_utf16, new_text, None, false, window, cx);
        }
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        new_selected_range_utf16: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.model_search_ime_focused(window) {
            self.replace_search_ime_text(range_utf16, new_text, true, window, cx);
        } else {
            self.replace_ime_text(
                range_utf16,
                new_text,
                new_selected_range_utf16,
                true,
                window,
                cx,
            );
        }
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        element_bounds: Bounds<Pixels>,
        window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        if self.model_search_ime_focused(window) {
            return Some(element_bounds);
        }
        self.editor_bounds = Some(element_bounds);
        let text = self.draft.text().to_owned();
        let range = utf16_to_char_range(&text, &range_utf16);
        let total = text.chars().count();
        let (line_index, line_start, line_end) = line_at_char(&text, range.start.min(total));
        let line_text: String = text
            .chars()
            .skip(line_start)
            .take(line_end - line_start)
            .collect();
        let top = element_bounds.top() + px(LINE_HEIGHT * line_index as f32);
        let bottom = top + px(LINE_HEIGHT);
        let left = element_bounds.left();
        let (x_start, x_end) = if line_text.is_empty() {
            (px(0.), px(2.))
        } else {
            let shaped = shape_line(window, &line_text);
            let start_col = range.start.min(line_end).saturating_sub(line_start);
            let end_col = range
                .end
                .clamp(range.start.min(line_end), line_end)
                .saturating_sub(line_start);
            let x_start = shaped.x_for_index(byte_index_for_char(&line_text, start_col));
            let x_end = shaped.x_for_index(byte_index_for_char(&line_text, end_col));
            (x_start, x_end.max(x_start + px(2.)))
        };
        Some(Bounds::from_corners(
            point(left + x_start, top),
            point(left + x_end, bottom),
        ))
    }

    fn character_index_for_point(
        &mut self,
        point: Point<Pixels>,
        window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        if self.model_search_ime_focused(window) {
            return None;
        }
        let bounds = self.editor_bounds?;
        let text = self.draft.text().to_owned();
        let local_y = (point.y.as_f32() - bounds.top().as_f32()).max(0.);
        let lines: Vec<&str> = text.split('\n').collect();
        let line_index = ((local_y / LINE_HEIGHT).floor() as usize).min(lines.len() - 1);
        let local_x = px(point.x.as_f32() - bounds.left().as_f32());
        let mut line_start = 0;
        for (index, line) in lines.iter().enumerate() {
            let line_chars = line.chars().count();
            if index != line_index {
                line_start += line_chars + 1;
                continue;
            }
            let byte = if line.is_empty() {
                0
            } else {
                shape_line(window, line).closest_index_for_x(local_x)
            };
            let char_in_line = line
                .char_indices()
                .take_while(|(offset, _)| *offset < byte)
                .count();
            return Some(char_to_utf16(&text, line_start + char_in_line));
        }
        None
    }

    fn set_selected_text_range(
        &mut self,
        range_utf16: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.model_search_ime_focused(window) {
            return;
        }
        let text = self.draft.text().to_owned();
        let range = utf16_to_char_range(&text, &range_utf16);
        self.draft.set_selection(range.start, range.end);
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn paste(&mut self, item: ClipboardItem, window: &mut Window, cx: &mut Context<Self>) {
        self.apply_clipboard(&item, window, cx);
    }

    fn text_length_utf16(
        &mut self,
        window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        if self.model_search_ime_focused(window) {
            return Some(self.model_search_query.encode_utf16().count());
        }
        Some(self.draft.text().encode_utf16().count())
    }
}
