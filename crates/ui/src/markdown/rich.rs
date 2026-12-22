// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 行内富文本到 GPUI `StyledText` 的布局与高亮构造。

use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

use gpui::{
    Div, Edges, Font, FontStyle, FontWeight, HighlightStyle, Hsla, Pixels, Rgba, SharedString,
    StrikethroughStyle, div, prelude::*, px,
};

use super::MarkdownKind;
use super::ast::Inline;
use crate::widgets::{SelectableText, SelectionHandle};
use theme::Theme;

/// 行内代码背景的圆角半径，对应原版 `--radius-md`。
const INLINE_CODE_RADIUS: Pixels = px(8.);
/// 行内代码背景相对文字向外扩出的间距：原版 `padding: 0 4px` 外加两侧 1px 留白。
const INLINE_CODE_PADDING: Edges<Pixels> = Edges {
    left: px(5.),
    right: px(5.),
    top: px(0.),
    bottom: px(0.),
};

pub(super) struct Fonts {
    pub(super) sans: Font,
    pub(super) mono: Font,
}

impl Fonts {
    pub(super) fn new(theme: &Theme) -> Self {
        Self {
            sans: theme.typography.sans_font(),
            mono: theme.typography.code_mono_font(),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct InlineBase {
    pub(super) color: Rgba,
    pub(super) weight: FontWeight,
}

#[derive(Clone, Copy, PartialEq)]
struct InlineStyle {
    color: Rgba,
    weight: FontWeight,
    italic: bool,
    strike: bool,
    code: bool,
}

pub(super) fn render_rich_text<'a>(
    theme: &Theme,
    inlines: &[Inline<'a>],
    base: InlineBase,
    fonts: &Fonts,
    layouts: Option<&LayoutCache>,
    kind: MarkdownKind,
    font_size: f32,
    line_height: f32,
    select: Option<(&SelectionHandle, SharedString)>,
) -> Div {
    let wrapper = div()
        .w_full()
        .min_w(px(0.))
        .font(fonts.sans.clone())
        .text_size(px(font_size))
        .line_height(px(line_height))
        .text_color(base.color)
        .font_weight(base.weight);
    let layout = match layouts {
        Some(cache) => cache.layout(theme, inlines, base, kind),
        None => Rc::new(build_layout(theme, inlines, base, kind)),
    };
    if layout.text.is_empty() {
        return wrapper;
    }
    let mut text = match select {
        Some((selection, block_id)) => SelectableText::new(
            block_id,
            layout.text.clone(),
            selection.clone(),
            theme.colors.quote_highlight_bg,
        ),
        None => SelectableText::plain(layout.text.clone()),
    }
    .with_highlights(layout.highlights.iter().cloned())
    .with_rounded_backgrounds(
        layout.code_ranges.iter().cloned(),
        theme.colors.inline_code_bg,
        INLINE_CODE_RADIUS,
        INLINE_CODE_PADDING,
    );
    if !layout.font_overrides.is_empty() {
        text = text.with_font_family_overrides(layout.font_overrides.iter().cloned());
    }
    wrapper.child(text)
}

/// 行内布局缓存，挂在每段 Markdown 的解析缓存上，生命周期随解析结果一起释放。
/// 键里的切片地址来自缓存语法树，保证同一地址下切片内容与生命周期不变。
#[derive(Default)]
pub(super) struct LayoutCache(RefCell<HashMap<LayoutKey, Rc<InlineLayout>>>);

impl LayoutCache {
    pub(super) fn new() -> Self {
        Self::default()
    }

    fn layout<'a>(
        &self,
        theme: &Theme,
        inlines: &[Inline<'a>],
        base: InlineBase,
        kind: MarkdownKind,
    ) -> Rc<InlineLayout> {
        let key = LayoutKey {
            ptr: inlines.as_ptr() as usize,
            len: inlines.len(),
            base_color: u32::from(base.color),
            base_weight: base.weight.0.to_bits(),
            kind,
            text_base: u32::from(theme.colors.text_base),
            text_accent: u32::from(theme.colors.text_accent),
            code_inline_ink: u32::from(theme.colors.code_inline_ink),
            inline_code_bg: u32::from(theme.colors.inline_code_bg),
            mono_family: theme.typography.code_mono.clone(),
        };
        if let Some(found) = self.0.borrow().get(&key) {
            return found.clone();
        }
        let layout = Rc::new(build_layout(theme, inlines, base, kind));
        self.0.borrow_mut().insert(key, layout.clone());
        layout
    }
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct LayoutKey {
    ptr: usize,
    len: usize,
    base_color: u32,
    base_weight: u32,
    kind: MarkdownKind,
    text_base: u32,
    text_accent: u32,
    code_inline_ink: u32,
    inline_code_bg: u32,
    mono_family: SharedString,
}

pub(super) struct InlineLayout {
    text: SharedString,
    highlights: Vec<(Range<usize>, HighlightStyle)>,
    font_overrides: Vec<(Range<usize>, SharedString)>,
    code_ranges: Vec<Range<usize>>,
}

struct LayoutBuilder {
    text: String,
    highlights: Vec<(Range<usize>, HighlightStyle)>,
    font_overrides: Vec<(Range<usize>, SharedString)>,
    code_ranges: Vec<Range<usize>>,
    mono_family: SharedString,
    open: Option<(usize, InlineStyle)>,
}

impl LayoutBuilder {
    fn new(mono_family: SharedString) -> Self {
        Self {
            text: String::new(),
            highlights: Vec::new(),
            font_overrides: Vec::new(),
            code_ranges: Vec::new(),
            mono_family,
            open: None,
        }
    }

    fn push(&mut self, text: &str, style: InlineStyle) {
        if text.is_empty() {
            return;
        }
        if self.open.is_some_and(|(_, open)| open != style) {
            self.flush();
        }
        if self.open.is_none() {
            self.open = Some((self.text.len(), style));
        }
        self.text.push_str(text);
    }

    fn flush(&mut self) {
        let Some((start, style)) = self.open.take() else {
            return;
        };
        let end = self.text.len();
        if start == end {
            return;
        }
        let color: Hsla = style.color.into();
        let highlight = HighlightStyle {
            color: Some(color),
            font_weight: Some(style.weight),
            font_style: style.italic.then_some(FontStyle::Italic),
            background_color: None,
            underline: None,
            strikethrough: style.strike.then_some(StrikethroughStyle {
                thickness: px(1.),
                color: Some(color),
            }),
            fade_out: None,
        };
        self.highlights.push((start..end, highlight));
        if style.code {
            self.code_ranges.push(start..end);
            self.font_overrides
                .push((start..end, self.mono_family.clone()));
        }
    }
}

fn build_layout<'a>(
    theme: &Theme,
    inlines: &[Inline<'a>],
    base: InlineBase,
    kind: MarkdownKind,
) -> InlineLayout {
    let mut builder = LayoutBuilder::new(theme.typography.code_mono.clone());
    let style = InlineStyle {
        color: base.color,
        weight: base.weight,
        italic: false,
        strike: false,
        code: false,
    };
    collect_layout(theme, inlines, style, kind, &mut builder);
    builder.flush();
    InlineLayout {
        text: SharedString::from(builder.text),
        highlights: builder.highlights,
        font_overrides: builder.font_overrides,
        code_ranges: builder.code_ranges,
    }
}

fn collect_layout<'a>(
    theme: &Theme,
    inlines: &[Inline<'a>],
    style: InlineStyle,
    kind: MarkdownKind,
    out: &mut LayoutBuilder,
) {
    for inline in inlines {
        match inline {
            Inline::Text(text) => out.push(text, style),
            Inline::SoftBreak => out.push(
                if kind == MarkdownKind::Input {
                    "\n"
                } else {
                    " "
                },
                style,
            ),
            Inline::HardBreak => out.push("\n", style),
            Inline::Code(text) => out.push(
                text,
                InlineStyle {
                    color: theme.colors.code_inline_ink,
                    weight: FontWeight::NORMAL,
                    code: true,
                    ..style
                },
            ),
            Inline::Strong(children) => collect_layout(
                theme,
                children,
                InlineStyle {
                    color: theme.colors.text_base,
                    weight: FontWeight::SEMIBOLD,
                    ..style
                },
                kind,
                out,
            ),
            Inline::Emphasis(children) => collect_layout(
                theme,
                children,
                InlineStyle {
                    italic: true,
                    ..style
                },
                kind,
                out,
            ),
            Inline::Strike(children) => collect_layout(
                theme,
                children,
                InlineStyle {
                    strike: true,
                    ..style
                },
                kind,
                out,
            ),
            Inline::Link { text, .. } => collect_layout(
                theme,
                text,
                InlineStyle {
                    color: theme.colors.text_accent,
                    ..style
                },
                kind,
                out,
            ),
        }
    }
}
