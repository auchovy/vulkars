// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 可选中文本与引用浮层定位：跨块选区、高亮矩形与鼠标交互。
//!
//! 时间线里的每个 Markdown 文本块在 `prepaint` 阶段把布局注册到
//! [`SelectionHandle`]，绘制时先画选区高亮再画文本；鼠标事件由覆盖时间线
//! 可视区的 [`layer`] 统一监听，命中测试直接使用各块最近一帧的布局 bounds。

use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

use gpui::{
    App, Bounds, ClickEvent, CursorStyle, DispatchPhase, Element, ElementId, GlobalElementId,
    HighlightStyle, Hitbox, HitboxBehavior, InspectorElementId, IntoElement, LayoutId, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, Rgba, SharedString, Size,
    StyledText, TextLayout, Window, canvas, div, fill, point, prelude::*, px, size,
};

use crate::icons::Icon;
use crate::theme::Theme;

/// 选区高度不超过该行数时视为短选区，浮层优先放在选区上方。
const SHORT_LINES: f32 = 3.;
/// 引用浮层与选区、时间线边界之间的间距。
const QUOTE_GAP: f32 = 8.;
/// 引用内容长度上限，与 Electron 端一致。
pub const QUOTE_MAX_LENGTH: usize = 20_000;

/// 文本块内的字节位置。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextPosition {
    pub block: SharedString,
    pub offset: usize,
}

/// 选区在窗口坐标系中的外接矩形与方向。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SelectionExtent {
    pub top: Pixels,
    pub bottom: Pixels,
    pub left: Pixels,
    pub right: Pixels,
    /// 选区总高度小于三行半，引用浮层会优先尝试上方。
    pub short: bool,
    /// 选区方向为反向（锚点在后）。
    pub backward: bool,
}

/// 选择层交给宿主的事件。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectionEvent {
    /// 用户在可选文本上按下鼠标，请求把键盘焦点交给会话区域。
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
    backward: bool,
}

#[derive(Default)]
struct SelectionState {
    anchor: Option<TextPosition>,
    focus: Option<TextPosition>,
    dragging: bool,
    viewport: Option<Bounds<Pixels>>,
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
            backward,
        })
    }

    fn resolve(&self) -> Option<OrderedSelection> {
        self.resolve_in(self.active_blocks())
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
        state.blocks = std::mem::take(&mut state.pending);
    }

    /// 在文本块的 `prepaint` 阶段登记布局与窗口坐标。
    pub fn register(
        &self,
        block_id: impl Into<SharedString>,
        text: impl Into<SharedString>,
        layout: TextLayout,
        bounds: Bounds<Pixels>,
    ) {
        self.0.borrow_mut().pending.push(RegisteredBlock {
            id: block_id.into(),
            text: text.into(),
            layout,
            bounds,
        });
    }

    pub fn set_viewport(&self, bounds: Bounds<Pixels>) {
        self.0.borrow_mut().viewport = Some(bounds);
    }

    pub fn viewport(&self) -> Option<Bounds<Pixels>> {
        self.0.borrow().viewport
    }

    pub fn clear(&self) -> bool {
        let mut state = self.0.borrow_mut();
        let changed = state.anchor.is_some() || state.focus.is_some() || state.dragging;
        state.anchor = None;
        state.focus = None;
        state.dragging = false;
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
        state.dragging = false;
        true
    }

    /// 当前选区的纯文本；跨块时以空行分隔。
    pub fn selected_text(&self) -> Option<String> {
        let state = self.0.borrow();
        let blocks = state.active_blocks();
        let selection = state.resolve()?;
        let mut output = String::new();
        for index in selection.start_ix..=selection.end_ix {
            let Some(range) = block_range(blocks, &selection, index) else {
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

    /// 选区在窗口坐标系里的外接矩形。
    pub fn extent(&self) -> Option<SelectionExtent> {
        let state = self.0.borrow();
        let blocks = state.active_blocks();
        let selection = state.resolve()?;
        let mut union: Option<Bounds<Pixels>> = None;
        let mut line_height = px(0.);
        for index in selection.start_ix..=selection.end_ix {
            let Some(range) = block_range(blocks, &selection, index) else {
                continue;
            };
            let block = &blocks[index];
            line_height = block.layout.line_height();
            for rect in range_rects(&block.layout, range) {
                union = Some(match union {
                    Some(current) => current.union(&rect),
                    None => rect,
                });
            }
        }
        let union = union?;
        if union.size.width <= px(0.) || union.size.height <= px(0.) {
            return None;
        }
        let short = f32::from(union.size.height) < f32::from(line_height) * (SHORT_LINES + 0.5);
        Some(SelectionExtent {
            top: union.top(),
            bottom: union.bottom(),
            left: union.left(),
            right: union.right(),
            short,
            backward: selection.backward,
        })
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

    fn mouse_down(&self, event: &MouseDownEvent) -> Vec<SelectionEvent> {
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
            return vec![SelectionEvent::Focus, SelectionEvent::Changed];
        }
        let had_selection = state.anchor.is_some() || state.focus.is_some();
        state.anchor = None;
        state.focus = None;
        state.dragging = false;
        if had_selection {
            vec![SelectionEvent::Changed]
        } else {
            Vec::new()
        }
    }

    fn mouse_move(&self, event: &MouseMoveEvent) -> bool {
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
        true
    }

    fn mouse_up(&self, event: &MouseUpEvent) -> bool {
        if event.button != MouseButton::Left {
            return false;
        }
        let mut state = self.0.borrow_mut();
        let was_dragging = state.dragging;
        state.dragging = false;
        was_dragging
    }
}

/// 覆盖时间线可视区的选择层：记录可视区 bounds 并统一监听窗口鼠标事件。
///
/// 调用方需要把它放进铺满时间线区域的绝对定位容器里。
pub fn layer(
    selection: SelectionHandle,
    on_event: impl Fn(SelectionEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let viewport_selection = selection.clone();
    let handler: Rc<dyn Fn(SelectionEvent, &mut Window, &mut App)> = Rc::new(on_event);
    canvas(
        move |bounds, _window, _cx| {
            viewport_selection.set_viewport(bounds);
        },
        move |_, (), window, _cx| {
            let down_selection = selection.clone();
            let on_down = handler.clone();
            window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                if phase != DispatchPhase::Bubble {
                    return;
                }
                for change in down_selection.mouse_down(event) {
                    on_down(change, window, cx);
                }
            });
            let move_selection = selection.clone();
            let on_move = handler.clone();
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                if phase != DispatchPhase::Bubble {
                    return;
                }
                if move_selection.mouse_move(event) {
                    on_move(SelectionEvent::Changed, window, cx);
                }
            });
            let up_selection = selection;
            let on_up = handler;
            window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                if phase != DispatchPhase::Bubble {
                    return;
                }
                if up_selection.mouse_up(event) {
                    on_up(SelectionEvent::Changed, window, cx);
                }
            });
        },
    )
    .size_full()
}

/// 可注册到选择系统的文本元素：绘制选区高亮、提供文本光标并上报布局。
pub struct SelectableText {
    block_id: SharedString,
    text: SharedString,
    styled: StyledText,
    selection: SelectionHandle,
    highlight: Rgba,
}

impl SelectableText {
    pub fn new(
        block_id: impl Into<SharedString>,
        text: impl Into<SharedString>,
        selection: SelectionHandle,
        highlight: Rgba,
    ) -> Self {
        let text = text.into();
        Self {
            block_id: block_id.into(),
            styled: StyledText::new(text.clone()),
            text,
            selection,
            highlight,
        }
    }

    pub fn with_highlights(
        mut self,
        highlights: impl IntoIterator<Item = (Range<usize>, HighlightStyle)>,
    ) -> Self {
        self.styled = self.styled.with_highlights(highlights);
        self
    }

    pub fn with_font_family_overrides(
        mut self,
        overrides: impl IntoIterator<Item = (Range<usize>, SharedString)>,
    ) -> Self {
        self.styled = self.styled.with_font_family_overrides(overrides);
        self
    }
}

impl Element for SelectableText {
    type RequestLayoutState = ();
    type PrepaintState = Hitbox;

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
    ) -> Hitbox {
        self.styled
            .prepaint(None, inspector_id, bounds, state, window, cx);
        let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
        self.selection.register(
            self.block_id.clone(),
            self.text.clone(),
            self.styled.layout().clone(),
            bounds,
        );
        hitbox
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _state: &mut Self::RequestLayoutState,
        hitbox: &mut Hitbox,
        window: &mut Window,
        cx: &mut App,
    ) {
        let layout = self.styled.layout().clone();
        let _ = layout.paint_background(window, cx);
        self.selection
            .paint_highlight(&self.block_id, &layout, window, self.highlight);
        if hitbox.is_hovered(window) {
            window.set_cursor_style(CursorStyle::IBeam, hitbox);
        }
        let _ = layout.paint_foreground(window, cx);
    }
}

/// 引用浮层的固定尺寸；定位计算与渲染共用，避免测量回写状态。
pub fn quote_panel_size(truncated: bool) -> Size<Pixels> {
    if truncated {
        size(px(171.), px(30.))
    } else {
        size(px(62.), px(30.))
    }
}

/// 引用浮层内容：选中文本后贴近选区显示，点击按钮把引用交给输入区。
pub fn quote_popup(
    theme: &Theme,
    truncated: bool,
    on_add: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let panel_size = quote_panel_size(truncated);
    let disabled = truncated;
    let button = div()
        .id("timeline-quote-add")
        .flex()
        .flex_1()
        .items_center()
        .justify_center()
        .gap(px(6.))
        .h(px(26.))
        .rounded(px(8.))
        .text_size(px(11.))
        .line_height(px(16.))
        .text_color(theme.colors.text_base)
        .when(!disabled, move |el| {
            el.cursor_pointer()
                .hover(|style| style.bg(theme.colors.overlay_hover))
                .on_click(on_add)
        })
        .when(disabled, |el| el.opacity(0.5))
        .child(Icon::OutlineQuote.view(14., theme.colors.text_base))
        .child("引用");

    div()
        .id("timeline-quote")
        .flex()
        .items_center()
        .gap(px(2.))
        .w(panel_size.width)
        .h(panel_size.height)
        .p(px(2.))
        .rounded(px(8.))
        .bg(if theme.is_dark {
            theme.colors.raised_bg
        } else {
            theme.colors.main_bg
        })
        .shadow(theme.menu_shadow())
        // 浮层内的按下不传播给选择层，避免点击按钮时先清掉选区。
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .when(truncated, |el| {
            el.child(
                div()
                    .px(px(8.))
                    .text_size(px(13.))
                    .line_height(px(18.))
                    .text_color(theme.colors.text_muted)
                    .child("所选内容过长"),
            )
        })
        .child(button)
}

/// 引用浮层定位，对齐 `packages/app/src/composer/quote-position.ts`。
pub fn quote_position(
    bounds: Bounds<Pixels>,
    extent: &SelectionExtent,
    panel_size: Size<Pixels>,
) -> Point<Pixels> {
    let gap = QUOTE_GAP;
    let bounds_top = f32::from(bounds.top());
    let bounds_bottom = f32::from(bounds.bottom());
    let bounds_left = f32::from(bounds.left());
    let bounds_right = f32::from(bounds.right());
    let width = f32::from(panel_size.width);
    let height = f32::from(panel_size.height);
    let extent_top = f32::from(extent.top);
    let extent_bottom = f32::from(extent.bottom);
    let extent_left = f32::from(extent.left);
    let extent_right = f32::from(extent.right);

    let pinned = bounds_bottom - height - gap;
    let above = extent_top - height - gap;
    let below = extent_bottom + gap;
    let fits_above = above >= bounds_top + gap && extent_top <= bounds_bottom;
    let fits_below = below + height <= bounds_bottom - gap && extent_bottom >= bounds_top;

    let top = if extent.short || extent.backward {
        if fits_above {
            above
        } else if fits_below {
            below
        } else {
            pinned
        }
    } else if fits_below {
        below
    } else if fits_above {
        above
    } else {
        pinned
    };
    let left = ((extent_left + extent_right - width) / 2.)
        .max(bounds_left + gap)
        .min((bounds_left + gap).max(bounds_right - width - gap));
    point(px(left), px(top))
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
