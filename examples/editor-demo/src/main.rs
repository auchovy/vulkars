// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! gpui-monaco 演示：Dark+ 主题 + Rust 语法高亮 + git diff 行标记。

use std::ops::Range;
use std::sync::Arc;

use gpui::{
    App, Bounds, Context, Entity, Focusable, Render, Subscription, TitlebarOptions, Window,
    WindowBounds, WindowOptions, div, prelude::*, px, rgb, rgba, size,
};
use gpui_monaco::diff::{DetailedLineRangeMapping, DiffOptions, compute_diff};
use gpui_monaco::options::{LineDecorationsWidth, RenderLineHighlight};
use gpui_monaco::text::{LineEnding, PointUtf16};
use gpui_monaco::{
    CodeEditor, CodeEditorEvent, DecorationColor, DecorationOptions, OverviewRulerDecoration,
    OverviewRulerLane, TextModel, Theme,
};

const BASE: &str = include_str!("../samples/base.rs");
const WORKING: &str = include_str!("../samples/working.rs");
const DARK_PLUS: &str = include_str!("../../../crates/app/src/editor/themes/dark_plus.json");
const DARK_VS: &str = include_str!("../../../crates/app/src/editor/themes/dark_vs.json");

#[derive(Clone, Copy)]
enum ChangeKind {
    Added,
    Removed,
    Modified,
}

#[derive(Default)]
struct DiffSummary {
    added: usize,
    removed: usize,
    modified: usize,
}

struct Demo {
    editor: Entity<CodeEditor>,
    summary: DiffSummary,
    line_ending: &'static str,
    _subscription: Subscription,
}

fn dark_plus() -> Arc<Theme> {
    let theme = Theme::from_vscode_json_with_includes(DARK_PLUS, &|include| {
        (include.trim_start_matches("./") == "dark_vs.json").then(|| DARK_VS.to_string())
    })
    .expect("Dark+ 主题解析失败");
    Arc::new(theme)
}

fn line_options(kind: ChangeKind) -> DecorationOptions {
    let (glyph, color, background, overview, tooltip) = match kind {
        ChangeKind::Added => ("+", 0x3fb950, 0x2ea04326, 0x2ea043cc, "git: 新增的行"),
        ChangeKind::Removed => ("-", 0xf85149, 0xf851491f, 0xf85149cc, "git: 删除的行"),
        ChangeKind::Modified => ("~", 0x58a6ff, 0x58a6ff1f, 0x58a6ffcc, "git: 修改的行"),
    };
    DecorationOptions {
        background: Some(rgba(background).into()),
        is_whole_line: true,
        gutter_bar: Some(rgb(color).into()),
        lines_decoration_text: Some((glyph.into(), rgb(color).into())),
        lines_decorations_tooltip: Some(tooltip.into()),
        overview_ruler: Some(OverviewRulerDecoration::new(
            DecorationColor::from(rgba(overview)),
            OverviewRulerLane::Right,
        )),
        ..Default::default()
    }
}

/// 把 0 起始、右端不包含的行号区间映射为覆盖整行的 UTF-16 范围。
fn rows_range(model: &TextModel, rows: Range<u32>) -> Range<PointUtf16> {
    debug_assert!(rows.start < rows.end, "装饰范围至少包含一行");
    let last = model.line_count().saturating_sub(1);
    let start = rows.start.min(last);
    let end = rows.end.saturating_sub(1).min(last);
    PointUtf16::new(start, 0)..PointUtf16::new(end, model.line_len_utf16(end))
}

fn build_decorations(
    model: &TextModel,
    changes: &[DetailedLineRangeMapping],
) -> (Vec<(Range<PointUtf16>, DecorationOptions)>, DiffSummary) {
    let mut decorations = Vec::new();
    let mut summary = DiffSummary::default();
    for change in changes {
        if change.original.is_empty() && !change.modified.is_empty() {
            summary.added += change.modified.len();
            decorations.push((
                rows_range(model, change.modified.to_rows()),
                line_options(ChangeKind::Added),
            ));
        } else if !change.original.is_empty() && change.modified.is_empty() {
            summary.removed += change.original.len();
            let last = model.line_count().saturating_sub(1) as usize;
            let row = change
                .modified
                .start_line_number
                .saturating_sub(1)
                .min(last) as u32;
            decorations.push((
                rows_range(model, row..row + 1),
                line_options(ChangeKind::Removed),
            ));
        } else if !change.original.is_empty() {
            summary.modified += change.modified.len().max(1);
            decorations.push((
                rows_range(model, change.modified.to_rows()),
                line_options(ChangeKind::Modified),
            ));
        }
    }
    (decorations, summary)
}

impl Demo {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let model = cx.new(|_| {
            TextModel::new(WORKING)
                .with_language("rust")
                .with_uri("file:///samples/working.rs")
        });
        let editor = cx.new(|cx| CodeEditor::new(model.clone(), window, cx));

        let base_lines: Vec<&str> = BASE.lines().collect();
        let working_lines: Vec<&str> = WORKING.lines().collect();
        let diff = compute_diff(&base_lines, &working_lines, &DiffOptions::default());
        let (decorations, summary) = build_decorations(model.read(cx), &diff.changes);
        model.update(cx, |model, cx| {
            model.delta_decorations_at(None, &[], decorations, cx);
        });

        editor.update(cx, |editor, cx| {
            let mut options = editor.options().clone();
            options.font_family = "Menlo".into();
            options.font_size = px(13.);
            options.line_height = Some(px(21.));
            options.line_decorations_width = LineDecorationsWidth::Pixels(px(24.));
            options.render_line_highlight = RenderLineHighlight::Line;
            editor.update_options(options, cx);
            editor.set_theme(dark_plus(), cx);
        });
        window.focus(&editor.focus_handle(cx), cx);

        let line_ending = match model.read(cx).line_ending() {
            LineEnding::Lf => "LF",
            LineEnding::Crlf => "CRLF",
        };
        let subscription = cx.subscribe(&editor, |_, _, _: &CodeEditorEvent, cx| cx.notify());
        Self {
            editor,
            summary,
            line_ending,
            _subscription: subscription,
        }
    }
}

fn stat(glyph: &'static str, count: usize, color: gpui::Rgba) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .gap_1()
        .child(div().text_color(color).child(glyph))
        .child(div().text_color(gpui::white()).child(count.to_string()))
}

impl Render for Demo {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let editor = self.editor.read(cx);
        let colors = editor.colors();
        let selections = editor.selections();
        let (line, column) = selections
            .first()
            .map_or((1, 1), |selection| selection.head.to_monaco());

        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(colors.background)
            .text_color(colors.widget_foreground)
            .font_family("Menlo")
            .text_size(px(12.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .px_3()
                    .py(px(8.))
                    .bg(colors.widget_background)
                    .border_b_1()
                    .border_color(colors.widget_border)
                    .child(div().text_color(colors.foreground).child("working.rs"))
                    .child(
                        div()
                            .text_color(colors.line_number)
                            .child("crates/editor-demo/samples · vs HEAD"),
                    )
                    .child(div().flex_1())
                    .child(stat("+", self.summary.added, rgb(0x3fb950)))
                    .child(stat("-", self.summary.removed, rgb(0xf85149)))
                    .child(stat("~", self.summary.modified, rgb(0x58a6ff))),
            )
            .child(div().flex_1().min_h_0().child(self.editor.clone()))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_4()
                    .px_3()
                    .py(px(4.))
                    .bg(rgb(0x007acc))
                    .text_color(gpui::white())
                    .child(format!("Ln {line}, Col {column}"))
                    .child("UTF-8")
                    .child(self.line_ending)
                    .child("Rust")
                    .child(div().flex_1())
                    .child("Dark+"),
            )
    }
}

fn main() {
    gpui_platform::application().run(|cx: &mut App| {
        gpui_monaco::init(cx);
        gpui_monaco::set_language_registry(cx, gpui_monaco_languages::registry());

        let bounds = Bounds::centered(None, size(px(1120.), px(760.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("gpui-monaco · git diff demo".into()),
                    ..Default::default()
                }),
                // gpui 默认在窗口失焦时把帧率压到 30fps，演示滚动会明显发涩。
                inactive_frame_interval: None,
                ..Default::default()
            },
            |window, cx| cx.new(|cx| Demo::new(window, cx)),
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
