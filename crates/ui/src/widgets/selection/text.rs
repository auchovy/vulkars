// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use std::ops::Range;

use gpui::{
    App, Bounds, CursorStyle, Element, ElementId, GlobalElementId, HighlightStyle, Hitbox,
    HitboxBehavior, InspectorElementId, LayoutId, Pixels, Rgba, SharedString, StyledText, Window,
};

use super::state::SelectionHandle;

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
