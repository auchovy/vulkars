// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use std::ops::Range;

use gpui::{
    App, Bounds, Corners, CursorStyle, Edges, Element, ElementId, GlobalElementId, HighlightStyle,
    Hitbox, HitboxBehavior, InspectorElementId, LayoutId, Pixels, Rgba, SharedString, StyledText,
    Window, fill, px,
};

use super::state::{RangeHeight, SelectionHandle, range_rects};

type TextBlock = (SharedString, SelectionHandle);

/// 文本元素：绘制圆角背景与选区高亮；可注册到选择系统并提供文本光标。
pub struct SelectableText {
    text: SharedString,
    styled: StyledText,
    block: Option<TextBlock>,
    highlight: Rgba,
    rounded_backgrounds: Vec<(Range<usize>, Rgba)>,
    rounded_radius: Pixels,
    rounded_padding: Edges<Pixels>,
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
            styled: StyledText::new(text.clone()),
            text,
            block: Some((block_id.into(), selection)),
            highlight,
            rounded_backgrounds: Vec::new(),
            rounded_radius: px(0.),
            rounded_padding: Edges::default(),
        }
    }

    /// 构造不接入选择系统的纯展示文本元素。
    pub fn plain(text: impl Into<SharedString>) -> Self {
        let text = text.into();
        Self {
            styled: StyledText::new(text.clone()),
            text,
            block: None,
            highlight: Rgba::default(),
            rounded_backgrounds: Vec::new(),
            rounded_radius: px(0.),
            rounded_padding: Edges::default(),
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

    pub fn with_rounded_backgrounds(
        mut self,
        ranges: impl IntoIterator<Item = Range<usize>>,
        background: Rgba,
        radius: Pixels,
        padding: Edges<Pixels>,
    ) -> Self {
        self.rounded_backgrounds = ranges
            .into_iter()
            .map(|range| (range, background))
            .collect();
        self.rounded_radius = radius;
        self.rounded_padding = padding;
        self
    }
}

impl Element for SelectableText {
    type RequestLayoutState = ();
    type PrepaintState = Option<(Hitbox, usize)>;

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
        self.block.as_ref().map(|(block_id, selection)| {
            let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
            let block_index = selection.register(
                block_id.clone(),
                self.text.clone(),
                self.styled.layout().clone(),
                bounds,
            );
            (hitbox, block_index)
        })
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _state: &mut Self::RequestLayoutState,
        state: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some((hitbox, _)) = state.as_mut()
            && hitbox.is_hovered(window)
        {
            window.set_cursor_style(CursorStyle::IBeam, hitbox);
        }
        let layout = self.styled.layout().clone();
        let rects = match (state.as_ref(), self.block.as_ref()) {
            (Some((_, block_index)), Some((block_id, selection))) => {
                selection.highlight_rects(block_id, *block_index, &layout)
            }
            _ => Vec::new(),
        };
        if self.rounded_backgrounds.is_empty() && rects.is_empty() {
            // 无选区且无圆角背景时走 StyledText 单遍绘制，避免两遍遍历文本行。
            self.styled
                .paint(None, None, bounds, _state, &mut (), window, cx);
            return;
        }
        let _ = layout.paint_background(window, cx);
        for (range, background) in &self.rounded_backgrounds {
            for rect in range_rects(&layout, range.clone(), RangeHeight::Font) {
                let rect = rect.extend(self.rounded_padding.clone());
                let radius = self
                    .rounded_radius
                    .min(rect.size.width * 0.5)
                    .min(rect.size.height * 0.5);
                window.paint_quad(
                    fill(rect, *background).corner_radii(Corners::all(radius)),
                );
            }
        }
        for rect in rects {
            window.paint_quad(fill(rect, self.highlight));
        }
        let _ = layout.paint_foreground(window, cx);
    }
}
