// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

use gpui::{
    Bounds, Pixels, Rgba, SharedString, TextLayout, Window, fill, point, px, size,
};

/// 文本块内的字节位置。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextPosition {
    pub block: SharedString,
    pub offset: usize,
}

#[derive(Clone)]
struct RegisteredBlock {
    id: SharedString,
    text: SharedString,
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
    /// 上一帧 `prepaint` 完成的块快照，供本帧 `render` 读取选区范围与浮层位置。
    blocks: Vec<RegisteredBlock>,
    /// 当前帧 `prepaint` 正在注册的块；非空时优先使用。
    pending: Vec<RegisteredBlock>,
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
}

/// 选择状态句柄；`ui` 层内部通过 `Rc<RefCell<_>>` 共享，不依赖 app 类型。
#[derive(Clone, Default)]
pub struct SelectionHandle(Rc<RefCell<SelectionState>>);

impl SelectionHandle {
    pub fn new() -> Self {
        Self::default()
    }

    /// 在文本块的 `prepaint` 阶段登记文本内容。
    pub fn register(&self, block_id: impl Into<SharedString>, text: impl Into<SharedString>) {
        self.0.borrow_mut().pending.push(RegisteredBlock {
            id: block_id.into(),
            text: text.into(),
        });
    }

    pub fn clear(&self) -> bool {
        let mut state = self.0.borrow_mut();
        let changed = state.anchor.is_some() || state.focus.is_some();
        state.anchor = None;
        state.focus = None;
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

    /// 当前选区的文档顺序端点，用于判定引用浮层是否已被 Escape 关闭。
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
        let (start, end) = {
            let blocks = state.active_blocks();
            let Some(first) = blocks.first() else {
                return false;
            };
            let Some(last) = blocks.last() else {
                return false;
            };
            (
                TextPosition {
                    block: first.id.clone(),
                    offset: 0,
                },
                TextPosition {
                    block: last.id.clone(),
                    offset: last.text.len(),
                },
            )
        };
        state.anchor = Some(start);
        state.focus = Some(end);
        true
    }

    /// 在文本块的 `paint` 阶段绘制本块内的选区高亮。
    pub fn paint_highlight(
        &self,
        block_id: &str,
        layout: &TextLayout,
        window: &mut Window,
        color: Rgba,
    ) {
        let rects = {
            let state = self.0.borrow();
            let blocks = state.active_blocks();
            let Some(selection) = state.resolve_in(blocks) else {
                return;
            };
            let Some(index) = blocks
                .iter()
                .position(|block| block.id.as_ref() == block_id)
            else {
                return;
            };
            let Some(range) = block_range(blocks, &selection, index) else {
                return;
            };
            range_rects(layout, range)
        };
        for rect in rects {
            window.paint_quad(fill(rect, color));
        }
    }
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

/// 把文本字节区间换算成逐视觉行的选区矩形。
fn range_rects(layout: &TextLayout, range: Range<usize>) -> Vec<Bounds<Pixels>> {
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
                            let y = line_top + line_height * visual_ix as f32;
                            rects.push(Bounds::new(
                                point(bounds.left() + x0, y),
                                size(width, line_height),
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
