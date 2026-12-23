// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 多行输入编辑器的受控视觉区域：选区底色、光标、文本行与输入层叠放。

use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

use gpui::{
    App, Bounds, Div, Element, ElementId, GlobalElementId, HighlightStyle, Hsla,
    InspectorElementId, IntoElement, LayoutId, Pixels, Point, SharedString, Stateful, StyledText,
    TextLayout, Window, combine_highlights, div, fill, point, prelude::*, px, size,
};

use theme::Theme;
use ui::widgets::{char_range_bytes, marked_underline_highlight};

pub const TEXT_SIZE: f32 = 15.;
pub const LINE_HEIGHT: f32 = 22.;

const CARET_WIDTH: f32 = 1.5;
const CARET_HEIGHT: f32 = 16.;
const CARET_OFFSET_Y: f32 = 3.;

/// 受控编辑器只读视图；`cursor` 与 `selection` 均使用字符索引。
pub struct EditorView<'a> {
    pub text: &'a str,
    /// 仅在聚焦时给出光标所在字符索引。
    pub cursor: Option<usize>,
    /// 非空选区的字符范围。
    pub selection: Option<Range<usize>>,
    /// 输入法组合范围的字符范围。
    pub marked: Option<Range<usize>>,
    pub placeholder: &'a str,
    pub focused: bool,
}

/// 最近一次布局得到的文本几何；宿主用它把鼠标坐标命中为字符索引。
#[derive(Clone, Default)]
pub struct EditorGeometry {
    layout: Rc<RefCell<Option<TextLayout>>>,
}

impl EditorGeometry {
    pub fn new() -> Self {
        Self::default()
    }

    /// 返回窗口坐标 `position` 命中的字符索引；尚未布局时为 `None`。
    pub fn char_index_at(&self, text: &str, position: Point<Pixels>) -> Option<usize> {
        let layout = self.layout.borrow();
        let layout = layout.as_ref()?;
        let byte = match layout.index_for_position(position) {
            Ok(index) | Err(index) => index,
        };
        Some(char_index_for_byte(text, byte))
    }

    fn record(&self, layout: TextLayout) {
        *self.layout.borrow_mut() = Some(layout);
    }
}

/// 输入法层：铺满文本区域的绝对定位容器。
pub fn input_layer(child: impl IntoElement) -> Div {
    div()
        .absolute()
        .top(px(0.))
        .left(px(0.))
        .w_full()
        .h_full()
        .child(child)
}

/// 渲染受控编辑器；焦点、鼠标与键盘事件由宿主挂到返回元素上。
pub fn render(
    theme: &Theme,
    view: &EditorView<'_>,
    geometry: &EditorGeometry,
    input_layer: impl IntoElement,
) -> Stateful<Div> {
    let body = if view.text.is_empty() {
        placeholder_row(theme, view.placeholder, view.focused)
    } else {
        div().w_full().child(editor_text(theme, view, geometry))
    };
    let body = div().relative().w_full().child(body).child(input_layer);
    let text_size = px(theme.typography.ui_px(TEXT_SIZE));
    let line_height = px(theme.typography.ui_px(LINE_HEIGHT));

    div()
        .id("composer-editor")
        .w_full()
        .flex()
        .flex_col()
        .pt(px(16.))
        .pr(px(8.))
        .pb(px(16.))
        .pl(px(18.))
        .text_size(text_size)
        .line_height(line_height)
        .text_color(theme.colors.text_base)
        .cursor_text()
        .child(body)
}

fn editor_text(theme: &Theme, view: &EditorView<'_>, geometry: &EditorGeometry) -> EditorText {
    let selection = view
        .selection
        .clone()
        .and_then(|range| char_range_bytes(view.text, range))
        .map(|range| {
            let color: Hsla = theme.colors.text_selection.into();
            (
                range,
                HighlightStyle {
                    background_color: Some(color),
                    ..Default::default()
                },
            )
        });
    let marked = view
        .marked
        .clone()
        .and_then(|range| char_range_bytes(view.text, range))
        .map(|range| (range, marked_underline_highlight()));
    let highlights = combine_highlights(selection, marked).collect::<Vec<_>>();
    let text: SharedString = view.text.to_owned().into();
    EditorText {
        styled: StyledText::new(text.clone()).with_highlights(highlights),
        text,
        cursor: view.cursor,
        caret_color: theme.colors.system_accent.into(),
        caret_height: px(theme.typography.ui_px(CARET_HEIGHT)),
        caret_offset_y: px(theme.typography.ui_px(CARET_OFFSET_Y)),
        geometry: geometry.clone(),
    }
}

fn placeholder_row(theme: &Theme, placeholder: &str, focused: bool) -> Div {
    div()
        .relative()
        .h(px(theme.typography.ui_px(LINE_HEIGHT)))
        .flex()
        .items_center()
        .when(focused, |el| {
            el.child(
                div()
                    .absolute()
                    .left(px(0.))
                    .top(px(theme.typography.ui_px(CARET_OFFSET_Y)))
                    .w(px(CARET_WIDTH))
                    .h(px(theme.typography.ui_px(CARET_HEIGHT)))
                    .bg(theme.colors.system_accent),
            )
        })
        .child(
            div()
                .text_color(theme.colors.text_secondary)
                .child(placeholder.to_string()),
        )
}

struct EditorText {
    styled: StyledText,
    text: SharedString,
    cursor: Option<usize>,
    caret_color: Hsla,
    caret_height: Pixels,
    caret_offset_y: Pixels,
    geometry: EditorGeometry,
}

impl Element for EditorText {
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
        self.geometry.record(self.styled.layout().clone());
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _state: &mut Self::RequestLayoutState,
        _prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let layout = self.styled.layout().clone();
        let _ = layout.paint_background(window, cx);
        let _ = layout.paint_foreground(window, cx);
        let Some(cursor) = self.cursor else {
            return;
        };
        let byte = byte_index_for_char(&self.text, cursor);
        let Some(origin) = layout.position_for_index(byte) else {
            return;
        };
        let caret = Bounds {
            origin: point(origin.x, origin.y + self.caret_offset_y),
            size: size(px(CARET_WIDTH), self.caret_height),
        };
        window.paint_quad(fill(caret, self.caret_color));
    }
}

fn byte_index_for_char(text: &str, char_index: usize) -> usize {
    text.char_indices()
        .nth(char_index)
        .map_or(text.len(), |(byte, _)| byte)
}

fn char_index_for_byte(text: &str, byte_index: usize) -> usize {
    let mut byte = byte_index.min(text.len());
    while !text.is_char_boundary(byte) {
        byte -= 1;
    }
    text[..byte].chars().count()
}
