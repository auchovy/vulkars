// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

use gpui::{
    Bounds, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, SharedString,
    TextLayout, point, px, size,
};

/// 文本块内的字节位置。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextPosition {
    pub block: SharedString,
    pub offset: usize,
}

/// 选择层交给宿主的事件。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectionEvent {
    /// 用户在可选文本上按下鼠标，请求把键盘焦点交给选择区域宿主。
    Focus,
    /// 选区内容或存在性发生变化。
    Changed,
}

#[derive(Clone)]
struct RegisteredBlock {
    id: SharedString,
    text: SharedString,
    layout: TextLayout,
    bounds: Bounds<Pixels>,
}

/// 已解析的文档顺序选区；块索引指向当帧注册的块顺序。
#[derive(Clone)]
struct OrderedSelection {
    start_ix: usize,
    start_offset: usize,
    end_ix: usize,
    end_offset: usize,
}

#[derive(Default)]
struct SelectionState {
    anchor: Option<TextPosition>,
    focus: Option<TextPosition>,
    /// 全选模式：选区覆盖所有当前及随后注册的块，不依赖首尾块 id。
    all: bool,
    dragging: bool,
    viewport: Option<Bounds<Pixels>>,
    /// 上一帧 `prepaint` 完成的块快照，供本帧 `render` 读取选区范围与浮层位置。
    blocks: Vec<RegisteredBlock>,
    /// 当前帧 `prepaint` 正在注册的块；非空时优先使用。
    pending: Vec<RegisteredBlock>,
    /// `pending` 中块 id 到下标，重复 prepaint 时 O(1) 覆盖。
    pending_index: HashMap<SharedString, usize>,
    /// 缓存选区解析结果，块在 `paint` 时无需重复线性查找端点。
    resolved: Option<OrderedSelection>,
    resolved_dirty: bool,
    /// 最近一次成功解析出的选区文本；端点滚出虚拟列表后复制仍可用。
    cached_text: Option<String>,
}

impl SelectionState {
    fn active_blocks(&self) -> &[RegisteredBlock] {
        if self.pending.is_empty() {
            &self.blocks
        } else {
            &self.pending
        }
    }

    fn resolve_in(&self, blocks: &[RegisteredBlock]) -> Option<OrderedSelection> {
        if self.all {
            let last = blocks.len().checked_sub(1)?;
            return Some(OrderedSelection {
                start_ix: 0,
                start_offset: 0,
                end_ix: last,
                end_offset: blocks[last].text.len(),
            });
        }
        let anchor = self.anchor.as_ref()?;
        let focus = self.focus.as_ref()?;
        let anchor_ix = blocks.iter().position(|block| block.id == anchor.block)?;
        let focus_ix = blocks.iter().position(|block| block.id == focus.block)?;
        let backward =
            anchor_ix > focus_ix || (anchor_ix == focus_ix && anchor.offset > focus.offset);
        let (start_ix, start_offset, end_ix, end_offset) = if backward {
            (focus_ix, focus.offset, anchor_ix, anchor.offset)
        } else {
            (anchor_ix, anchor.offset, focus_ix, focus.offset)
        };
        Some(OrderedSelection {
            start_ix,
            start_offset,
            end_ix,
            end_offset,
        })
    }

    fn resolve(&self) -> Option<OrderedSelection> {
        self.resolve_in(self.active_blocks())
    }

    /// 用当前注册块刷新选区文本缓存；解析失败时保留旧缓存。
    fn refresh_cached_text(&mut self) {
        let text = {
            let blocks = if self.pending.is_empty() {
                &self.blocks
            } else {
                &self.pending
            };
            self.resolve_in(blocks)
                .and_then(|selection| selection_text(blocks, &selection))
        };
        if let Some(text) = text {
            self.cached_text = Some(text);
        }
    }

    fn resolve_cached(&mut self) -> Option<OrderedSelection> {
        if !self.all && (self.anchor.is_none() || self.focus.is_none()) {
            return None;
        }
        if self.resolved_dirty {
            self.resolved = self.resolve_in(self.active_blocks());
            self.resolved_dirty = false;
        }
        self.resolved.clone()
    }

    fn hit(&self, position: Point<Pixels>) -> Option<(usize, usize)> {
        let blocks = self.active_blocks();
        let index = blocks.iter().rposition(|block| {
            position.x >= block.bounds.left()
                && position.x <= block.bounds.right()
                && position.y >= block.bounds.top()
                && position.y <= block.bounds.bottom()
        })?;
        let block = &blocks[index];
        Some((
            index,
            offset_for_position(&block.layout, &block.text, position),
        ))
    }

    /// 拖拽到文本块之外时仍吸附到最近的块，选区不会在块间停顿。
    fn nearest_position(&self, position: Point<Pixels>) -> Option<TextPosition> {
        let blocks = self.active_blocks();
        if blocks.is_empty() {
            return None;
        }
        if let Some((index, offset)) = self.hit(position) {
            return Some(TextPosition {
                block: blocks[index].id.clone(),
                offset,
            });
        }
        let first = blocks.first()?;
        if position.y < first.bounds.top() {
            return Some(TextPosition {
                block: first.id.clone(),
                offset: 0,
            });
        }
        let last = blocks.last()?;
        if position.y > last.bounds.bottom() {
            return Some(TextPosition {
                block: last.id.clone(),
                offset: last.text.len(),
            });
        }
        let index = blocks
            .iter()
            .enumerate()
            .min_by(|(_, left), (_, right)| {
                vertical_distance(&left.bounds, position.y)
                    .partial_cmp(&vertical_distance(&right.bounds, position.y))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .map(|(index, _)| index)?;
        let block = &blocks[index];
        Some(TextPosition {
            block: block.id.clone(),
            offset: offset_for_position(&block.layout, &block.text, position),
        })
    }
}

/// 选择状态句柄；`ui` 层内部通过 `Rc<RefCell<_>>` 共享，不依赖 app 类型。
#[derive(Clone, Default)]
pub struct SelectionHandle(Rc<RefCell<SelectionState>>);

impl SelectionHandle {
    pub fn new() -> Self {
        Self::default()
    }

    /// 每帧渲染入口调用：把上一帧 `prepaint` 注册的块转为本帧可读快照。
    pub fn begin_frame(&self) {
        let mut state = self.0.borrow_mut();
        let state = &mut *state;
        // 交换两个缓冲区，避免每帧重新分配块列表。
        std::mem::swap(&mut state.blocks, &mut state.pending);
        state.pending.clear();
        state.pending_index.clear();
        state.resolved_dirty = true;
    }

    /// 在文本块的 `prepaint` 阶段登记文本内容、布局与窗口坐标，返回块在当前帧的序号。
    pub fn register(
        &self,
        block_id: impl Into<SharedString>,
        text: impl Into<SharedString>,
        layout: TextLayout,
        bounds: Bounds<Pixels>,
    ) -> usize {
        let id = block_id.into();
        let mut state = self.0.borrow_mut();
        let block = RegisteredBlock {
            id: id.clone(),
            text: text.into(),
            layout,
            bounds,
        };
        // 滚动重绘只重复 prepaint 而不重建根视图，同块按 id 覆盖而不是追加。
        if let Some(&index) = state.pending_index.get(&id) {
            state.pending[index] = block;
            state.resolved_dirty = true;
            return index;
        }
        let index = state.pending.len();
        state.pending_index.insert(id, index);
        state.pending.push(block);
        state.resolved_dirty = true;
        index
    }

    pub(super) fn set_viewport(&self, bounds: Bounds<Pixels>) {
        self.0.borrow_mut().viewport = Some(bounds);
    }

    pub fn clear(&self) -> bool {
        let mut state = self.0.borrow_mut();
        let changed =
            state.anchor.is_some() || state.focus.is_some() || state.all || state.dragging;
        state.anchor = None;
        state.focus = None;
        state.all = false;
        state.dragging = false;
        state.resolved_dirty = true;
        state.cached_text = None;
        changed
    }

    pub fn is_empty(&self) -> bool {
        let state = self.0.borrow();
        match state.resolve() {
            Some(selection) => {
                selection.start_ix == selection.end_ix
                    && selection.start_offset == selection.end_offset
            }
            None => true,
        }
    }

    /// 当前选区的文档顺序端点。
    pub fn range(&self) -> Option<(TextPosition, TextPosition)> {
        let state = self.0.borrow();
        let blocks = state.active_blocks();
        let selection = state.resolve()?;
        let start = TextPosition {
            block: blocks.get(selection.start_ix)?.id.clone(),
            offset: selection.start_offset,
        };
        let end = TextPosition {
            block: blocks.get(selection.end_ix)?.id.clone(),
            offset: selection.end_offset,
        };
        Some((start, end))
    }

    pub fn select_all(&self) -> bool {
        let mut state = self.0.borrow_mut();
        if state.active_blocks().is_empty() {
            return false;
        }
        state.all = true;
        state.anchor = None;
        state.focus = None;
        state.dragging = false;
        state.resolved_dirty = true;
        state.cached_text = None;
        true
    }

    /// 当前是否处于整页全选模式。
    pub fn is_select_all(&self) -> bool {
        self.0.borrow().all
    }

    /// 当前选区的纯文本；跨块时以空行分隔。
    ///
    /// 选区端点滚出虚拟列表后无法从当前注册块解析，此时返回最近一次
    /// 成功解析并缓存的文本。
    pub fn selected_text(&self) -> Option<String> {
        let mut state = self.0.borrow_mut();
        let resolved = {
            let blocks = if state.pending.is_empty() {
                &state.blocks
            } else {
                &state.pending
            };
            state
                .resolve_in(blocks)
                .and_then(|selection| selection_text(blocks, &selection))
        };
        if let Some(text) = resolved {
            state.cached_text = Some(text.clone());
            Some(text)
        } else {
            state.cached_text.clone()
        }
    }

    /// 计算本块内的选区高亮矩形；无选区或不落在本块时返回空列表。
    ///
    /// `index` 是 `prepaint` 登记时返回的块序号，用于直接定位块而不必每块线性查找。
    pub fn highlight_rects(
        &self,
        block_id: &str,
        index: usize,
        layout: &TextLayout,
    ) -> Vec<Bounds<Pixels>> {
        let mut state = self.0.borrow_mut();
        let Some(selection) = state.resolve_cached() else {
            return Vec::new();
        };
        let blocks = state.active_blocks();
        let Some(index) = resolve_block_index(blocks, block_id, index) else {
            return Vec::new();
        };
        let Some(range) = block_range(blocks, &selection, index) else {
            return Vec::new();
        };
        range_rects(layout, range, RangeHeight::Line)
    }

    pub(super) fn mouse_down(&self, event: &MouseDownEvent) -> Vec<SelectionEvent> {
        if event.button != MouseButton::Left {
            return Vec::new();
        }
        let mut state = self.0.borrow_mut();
        if let Some(viewport) = state.viewport
            && !viewport.contains(&event.position)
        {
            return Vec::new();
        }
        if let Some((index, offset)) = state.hit(event.position) {
            let (block, text) = {
                let blocks = state.active_blocks();
                (blocks[index].id.clone(), blocks[index].text.clone())
            };
            let position = TextPosition { block, offset };
            state.all = false;
            if event.click_count >= 3 {
                let range = line_range(&text, offset);
                state.anchor = Some(TextPosition {
                    block: position.block.clone(),
                    offset: range.start,
                });
                state.focus = Some(TextPosition {
                    block: position.block,
                    offset: range.end,
                });
                state.dragging = false;
            } else if event.click_count == 2 {
                let range = word_range(&text, offset);
                state.anchor = Some(TextPosition {
                    block: position.block.clone(),
                    offset: range.start,
                });
                state.focus = Some(TextPosition {
                    block: position.block,
                    offset: range.end,
                });
                state.dragging = false;
            } else if event.modifiers.shift && state.anchor.is_some() {
                state.focus = Some(position);
                state.dragging = true;
            } else {
                state.anchor = Some(position.clone());
                state.focus = Some(position);
                state.dragging = true;
            }
            state.resolved_dirty = true;
            state.cached_text = None;
            return vec![SelectionEvent::Focus, SelectionEvent::Changed];
        }
        let had_selection = state.anchor.is_some() || state.focus.is_some() || state.all;
        state.anchor = None;
        state.focus = None;
        state.all = false;
        state.dragging = false;
        state.resolved_dirty = true;
        state.cached_text = None;
        if had_selection {
            vec![SelectionEvent::Changed]
        } else {
            Vec::new()
        }
    }

    pub(super) fn mouse_move(&self, event: &MouseMoveEvent) -> bool {
        let mut state = self.0.borrow_mut();
        if !state.dragging {
            return false;
        }
        if event.pressed_button != Some(MouseButton::Left) {
            state.dragging = false;
            return false;
        }
        let Some(position) = state.nearest_position(event.position) else {
            return false;
        };
        if state.focus.as_ref() == Some(&position) {
            return false;
        }
        state.focus = Some(position);
        state.resolved_dirty = true;
        state.cached_text = None;
        true
    }

    pub(super) fn mouse_up(&self, event: &MouseUpEvent) -> bool {
        if event.button != MouseButton::Left {
            return false;
        }
        let mut state = self.0.borrow_mut();
        let was_dragging = state.dragging;
        state.dragging = false;
        state.refresh_cached_text();
        was_dragging
    }
}

fn selection_text(blocks: &[RegisteredBlock], selection: &OrderedSelection) -> Option<String> {
    let mut output = String::new();
    for index in selection.start_ix..=selection.end_ix {
        let Some(range) = block_range(blocks, selection, index) else {
            continue;
        };
        let slice = &blocks[index].text[range];
        if slice.is_empty() {
            continue;
        }
        if !output.is_empty() && !output.ends_with('\n') {
            output.push_str("\n\n");
        }
        output.push_str(slice);
    }
    let trimmed = output.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

fn resolve_block_index(blocks: &[RegisteredBlock], block_id: &str, index: usize) -> Option<usize> {
    if blocks
        .get(index)
        .is_some_and(|block| block.id.as_ref() == block_id)
    {
        return Some(index);
    }
    blocks
        .iter()
        .position(|block| block.id.as_ref() == block_id)
}

fn block_range(
    blocks: &[RegisteredBlock],
    selection: &OrderedSelection,
    index: usize,
) -> Option<Range<usize>> {
    if index < selection.start_ix || index > selection.end_ix {
        return None;
    }
    let text = &blocks.get(index)?.text;
    let from = if index == selection.start_ix {
        clamp_offset(text, selection.start_offset)
    } else {
        0
    };
    let to = if index == selection.end_ix {
        clamp_offset(text, selection.end_offset)
    } else {
        text.len()
    };
    (to > from).then_some(from..to)
}

fn clamp_offset(text: &str, offset: usize) -> usize {
    let mut offset = offset.min(text.len());
    while offset > 0 && !text.is_char_boundary(offset) {
        offset -= 1;
    }
    offset
}

fn vertical_distance(bounds: &Bounds<Pixels>, y: Pixels) -> f32 {
    if y < bounds.top() {
        f32::from(bounds.top() - y)
    } else if y > bounds.bottom() {
        f32::from(y - bounds.bottom())
    } else {
        0.
    }
}

/// 文本区间矩形的纵向范围。
#[derive(Clone, Copy, PartialEq)]
pub(super) enum RangeHeight {
    /// 覆盖整行行高，用于选区高亮。
    Line,
    /// 贴合字体自身的 ascent + descent，用于行内代码背景。
    Font,
}

/// 把文本字节区间换算成逐视觉行的矩形。
pub(super) fn range_rects(
    layout: &TextLayout,
    range: Range<usize>,
    height: RangeHeight,
) -> Vec<Bounds<Pixels>> {
    let bounds = layout.bounds();
    let line_height = layout.line_height();
    let mut rects = Vec::new();
    let mut line_top = bounds.top();
    let mut line_start = 0usize;

    for line in layout.line_layouts() {
        let line_len = line.len();
        let line_end = line_start + line_len;
        if range.start < line_end && range.end > line_start {
            let selected_start = range.start.clamp(line_start, line_end) - line_start;
            let selected_end = range.end.clamp(line_start, line_end) - line_start;
            if selected_end > selected_start {
                let unwrapped = &line.unwrapped_layout;
                let (offset_y, rect_height) = match height {
                    RangeHeight::Line => (px(0.), line_height),
                    RangeHeight::Font => {
                        let font_height = unwrapped.ascent + unwrapped.descent;
                        ((line_height - font_height) * 0.5, font_height)
                    }
                };
                let boundaries = line.wrap_boundaries();
                let mut visual_start = 0usize;
                for visual_ix in 0..=boundaries.len() {
                    let visual_end = if visual_ix < boundaries.len() {
                        let boundary = boundaries[visual_ix];
                        unwrapped.runs[boundary.run_ix].glyphs[boundary.glyph_ix].index
                    } else {
                        line_len
                    };
                    let from = selected_start.max(visual_start);
                    let to = selected_end.min(visual_end);
                    if to > from {
                        // `x_for_index` 以整条源行为坐标，需要减去视觉行起点。
                        let line_x = unwrapped.x_for_index(visual_start);
                        let x0 = unwrapped.x_for_index(from) - line_x;
                        let x1 = unwrapped.x_for_index(to) - line_x;
                        let width = x1 - x0;
                        if width > px(0.) {
                            let y = line_top + line_height * visual_ix as f32 + offset_y;
                            rects.push(Bounds::new(
                                point(bounds.left() + x0, y),
                                size(width, rect_height),
                            ));
                        }
                    }
                    visual_start = visual_end;
                }
            }
        }
        line_top += line.size(line_height).height;
        line_start = line_end + 1;
    }
    rects
}

fn offset_for_position(layout: &TextLayout, text: &str, position: Point<Pixels>) -> usize {
    let bounds = layout.bounds();
    if position.y < bounds.top() {
        return 0;
    }
    if position.y >= bounds.bottom() {
        return text.len();
    }
    let clamped = point(position.x.max(bounds.left()), position.y);
    let mut offset = match layout.index_for_position(clamped) {
        Ok(offset) | Err(offset) => offset,
    };
    offset = clamp_offset(text, offset);
    // 同一视觉行内落在字符右半边时前进到下一个边界。
    if let Some(ch) = text[offset..].chars().next() {
        let next = offset + ch.len_utf8();
        if let (Some(current), Some(after)) = (
            layout.position_for_index(offset),
            layout.position_for_index(next),
        ) && current.y == after.y
        {
            let mid = (f32::from(current.x) + f32::from(after.x)) / 2.;
            if f32::from(position.x) > mid {
                offset = next;
            }
        }
    }
    offset
}

fn word_range(text: &str, offset: usize) -> Range<usize> {
    let mut offset = clamp_offset(text, offset);
    if offset == text.len() && offset > 0 {
        offset = text[..offset]
            .char_indices()
            .last()
            .map_or(0, |(index, _)| index);
    }
    let Some(ch) = text[offset..].chars().next() else {
        return offset..offset;
    };
    if is_cjk(ch) {
        return offset..offset + ch.len_utf8();
    }
    let class = |c: char| -> u8 {
        if c.is_whitespace() {
            0
        } else if c.is_alphanumeric() || c == '_' {
            1
        } else {
            2
        }
    };
    let target = class(ch);
    let start = text[..offset]
        .char_indices()
        .rev()
        .take_while(|(_, c)| class(*c) == target)
        .last()
        .map_or(offset, |(index, _)| index);
    let end = offset
        + text[offset..]
            .chars()
            .take_while(|c| class(*c) == target)
            .map(char::len_utf8)
            .sum::<usize>();
    start..end
}

fn line_range(text: &str, offset: usize) -> Range<usize> {
    let offset = clamp_offset(text, offset);
    let start = text[..offset].rfind('\n').map_or(0, |index| index + 1);
    let end = text[offset..]
        .find('\n')
        .map_or(text.len(), |index| offset + index);
    start..end
}

fn is_cjk(c: char) -> bool {
    matches!(
        c as u32,
        0x3040..=0x30ff
            | 0x3400..=0x4dbf
            | 0x4e00..=0x9fff
            | 0xac00..=0xd7af
            | 0xf900..=0xfaff
            | 0x20000..=0x2ebef
    )
}
