// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 行内富文本到 GPUI `StyledText` 的布局与高亮构造。

use std::ops::Range;

use gpui::{
    Div, Font, FontFallbacks, FontStyle, FontWeight, HighlightStyle, Hsla, Rgba, SharedString,
    StrikethroughStyle, StyledText, div, prelude::*, px,
};

use super::MarkdownKind;
use super::ast::Inline;
use crate::selection::{SelectableText, SelectionHandle};
use crate::theme::Theme;

/// 等宽字体族；CSS 的 `--font-family-mono-default` 以 Menlo 开头。
const MONO_FONT_FAMILY: &str = "Menlo";
/// 与 CSS mono 栈一致的 CJK 回退字体，避免代码中的中文显示为缺字。
const CJK_FALLBACKS: [&str; 2] = ["PingFang SC", "Microsoft YaHei"];

pub(super) struct Fonts {
    pub(super) sans: Font,
    pub(super) mono: Font,
}

impl Fonts {
    pub(super) fn new() -> Self {
        let fallbacks = Some(cjk_fallbacks());
        Self {
            sans: Font {
                family: ".SystemUIFont".into(),
                fallbacks: fallbacks.clone(),
                ..Default::default()
            },
            mono: Font {
                family: MONO_FONT_FAMILY.into(),
                fallbacks,
                ..Default::default()
            },
        }
    }
}

fn cjk_fallbacks() -> FontFallbacks {
    let fonts = CJK_FALLBACKS.iter().map(|s| (*s).to_owned()).collect();
    FontFallbacks::from_fonts(fonts)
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
    let layout = build_layout(theme, inlines, base, kind);
    if layout.text.is_empty() {
        return wrapper;
    }
    if let Some((selection, block_id)) = select {
        let mut text = SelectableText::new(
            block_id,
            layout.text,
            selection.clone(),
            theme.colors.quote_highlight_bg,
        )
        .with_highlights(layout.highlights);
        if !layout.font_overrides.is_empty() {
            text = text.with_font_family_overrides(layout.font_overrides);
        }
        return wrapper.child(text);
    }
    let mut styled =
        StyledText::new(SharedString::from(layout.text)).with_highlights(layout.highlights);
    if !layout.font_overrides.is_empty() {
        styled = styled.with_font_family_overrides(layout.font_overrides);
    }
    wrapper.child(styled)
}

struct InlineLayout {
    text: String,
    highlights: Vec<(Range<usize>, HighlightStyle)>,
    font_overrides: Vec<(Range<usize>, SharedString)>,
}

struct LayoutBuilder {
    text: String,
    highlights: Vec<(Range<usize>, HighlightStyle)>,
    font_overrides: Vec<(Range<usize>, SharedString)>,
    open: Option<(usize, InlineStyle)>,
}

impl LayoutBuilder {
    fn new() -> Self {
        Self {
            text: String::new(),
            highlights: Vec::new(),
            font_overrides: Vec::new(),
            open: None,
        }
    }

    fn push(&mut self, theme: &Theme, text: &str, style: InlineStyle) {
        if text.is_empty() {
            return;
        }
        if self.open.is_some_and(|(_, open)| open != style) {
            self.flush(theme);
        }
        if self.open.is_none() {
            self.open = Some((self.text.len(), style));
        }
        self.text.push_str(text);
    }

    fn flush(&mut self, theme: &Theme) {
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
            background_color: style.code.then(|| theme.colors.inline_code_bg.into()),
            underline: None,
            strikethrough: style.strike.then_some(StrikethroughStyle {
                thickness: px(1.),
                color: Some(color),
            }),
            fade_out: None,
        };
        self.highlights.push((start..end, highlight));
        if style.code {
            self.font_overrides
                .push((start..end, MONO_FONT_FAMILY.into()));
        }
    }
}

fn build_layout<'a>(
    theme: &Theme,
    inlines: &[Inline<'a>],
    base: InlineBase,
    kind: MarkdownKind,
) -> InlineLayout {
    let mut builder = LayoutBuilder::new();
    let style = InlineStyle {
        color: base.color,
        weight: base.weight,
        italic: false,
        strike: false,
        code: false,
    };
    collect_layout(theme, inlines, style, kind, &mut builder);
    builder.flush(theme);
    InlineLayout {
        text: builder.text,
        highlights: builder.highlights,
        font_overrides: builder.font_overrides,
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
            Inline::Text(text) => out.push(theme, text, style),
            Inline::SoftBreak => out.push(
                theme,
                if kind == MarkdownKind::Input {
                    "\n"
                } else {
                    " "
                },
                style,
            ),
            Inline::HardBreak => out.push(theme, "\n", style),
            Inline::Code(text) => out.push(
                theme,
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
