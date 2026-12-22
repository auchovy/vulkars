// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 内嵌终端面板：把 `terminal` 引擎接到 GPUI 视图。
//!
//! 终端状态与 PTY 事件循环在 `terminal` crate 中；本模块负责焦点、键盘与鼠标
//! 交互、网格尺寸同步，以及按行缓存 shaping 结果的画布绘制。

use std::path::PathBuf;
use std::sync::Arc;

use ::terminal::{CursorShapeView, KeyInput, Palette, Rgb, Snapshot, Terminal, TerminalEvent};
use gpui::{
    App, BorderStyle, Bounds, ClickEvent, ClipboardItem, Context, FocusHandle, Font, FontStyle,
    FontWeight, Hsla, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, Point, Render, Rgba, ScrollDelta, ScrollEvent, SharedString,
    StrikethroughStyle, TextAlign, TextRun, UnderlineStyle, Window, canvas, fill, outline, point,
    prelude::*, px, size,
};
use tokio::sync::mpsc;
use theme::{Theme, Typography};

pub(crate) mod view;

const FONT_SIZE: f32 = 13.;
const LINE_HEIGHT: f32 = 18.;
const MIN_CELL_WIDTH: f32 = 6.;

/// 终端面板实体。
pub struct Screen {
    focus_handle: FocusHandle,
    terminal: Option<Terminal>,
    /// 每次启动递增，旧事件循环迟到的事件按代际丢弃。
    generation: u64,
    palette: Option<Palette>,
    error: Option<String>,
    /// 最近一次启动使用的工作目录，供错误覆盖层重新启动使用。
    last_cwd: Option<PathBuf>,
    bounds: Option<Bounds<Pixels>>,
    cell_width: Pixels,
    cell_height: Pixels,
    snapshot: Option<Snapshot>,
    dirty: bool,
    dragging: bool,
    drag_anchor: Option<(usize, usize)>,
    scroll_remainder: f32,
    lines: Vec<CachedLine>,
    /// 最近一次绘制使用的等宽字体族，用于检测代码字体设置变化。
    font_family: Option<SharedString>,
    /// 最近一次绘制使用的字号，用于检测界面字号设置变化。
    font_size: Option<Pixels>,
}

impl Screen {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            focus_handle: cx.focus_handle(),
            terminal: None,
            generation: 0,
            palette: None,
            error: None,
            last_cwd: None,
            bounds: None,
            cell_width: px(8.),
            cell_height: px(LINE_HEIGHT),
            snapshot: None,
            dirty: false,
            dragging: false,
            drag_anchor: None,
            scroll_remainder: 0.,
            lines: Vec::new(),
            font_family: None,
            font_size: None,
        }
    }

    /// 尚未启动时按给定工作目录启动 shell。
    pub fn ensure_started(&mut self, cwd: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if self.terminal.is_some() {
            return;
        }
        self.spawn(cwd, window, cx);
    }

    /// 结束当前会话并启动新的 shell，同时打开面板后调用。
    pub fn restart(&mut self, cwd: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.terminal = None;
        self.snapshot = None;
        self.error = None;
        self.lines.clear();
        self.dragging = false;
        self.drag_anchor = None;
        self.scroll_remainder = 0.;
        self.spawn(cwd, window, cx);
    }

    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus_handle, cx);
    }

    pub fn clear(&mut self, cx: &mut Context<Self>) {
        if let Some(terminal) = &self.terminal {
            terminal.clear();
            self.dirty = true;
            cx.notify();
        }
    }

    fn restart_last(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let cwd = self
            .last_cwd
            .clone()
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_default());
        self.restart(cwd, window, cx);
        self.focus(window, cx);
    }

    fn spawn(&mut self, cwd: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.generation = self.generation.wrapping_add(1);
        let generation = self.generation;
        self.last_cwd = Some(cwd.clone());
        self.error = None;
        self.snapshot = None;
        self.dirty = true;
        self.lines.clear();

        let theme = Theme::from_appearance(window.appearance());
        let palette = palette_from_theme(&theme);
        self.palette = Some(palette);
        let (cell_width, cell_height) = measure_cell(window, &theme.typography);
        self.cell_width = cell_width;
        self.cell_height = cell_height;

        let options = ::terminal::SpawnOptions {
            working_directory: Some(cwd),
            cols: 80,
            rows: 24,
            cell_width: pixels_to_cells(cell_width),
            cell_height: pixels_to_cells(cell_height),
            palette,
            window_id: window.window_handle().window_id().as_u64(),
            ..Default::default()
        };
        let (events, mut receiver) = mpsc::unbounded_channel();
        match Terminal::spawn(options, events) {
            Ok(terminal) => {
                self.terminal = Some(terminal);
                cx.spawn(async move |this, cx| {
                    while let Some(event) = receiver.recv().await {
                        let alive = this
                            .update(cx, |screen, cx| screen.handle_event(generation, event, cx))
                            .is_ok();
                        if !alive {
                            break;
                        }
                    }
                })
                .detach();
            }
            Err(error) => {
                self.terminal = None;
                self.error = Some(error.to_string());
            }
        }
    }

    fn handle_event(&mut self, generation: u64, event: TerminalEvent, cx: &mut Context<Self>) {
        if generation != self.generation {
            return;
        }
        match event {
            TerminalEvent::Wakeup => {
                self.dirty = true;
                cx.notify();
            }
            TerminalEvent::Title(_) | TerminalEvent::Bell => {}
            TerminalEvent::ClipboardStore(text) => {
                cx.write_to_clipboard(ClipboardItem::new_string(text));
            }
            TerminalEvent::Exit => {
                self.terminal = None;
                self.snapshot = None;
                self.error = Some("终端已退出".to_owned());
                self.dirty = true;
                cx.notify();
            }
        }
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        let modifiers = event.keystroke.modifiers;
        let primary_shortcut = if cfg!(target_os = "macos") {
            modifiers.platform
        } else {
            modifiers.control && modifiers.shift
        };
        if primary_shortcut && key == "c" {
            let text = self
                .terminal
                .as_ref()
                .and_then(|terminal| terminal.selection_text());
            if let Some(text) = text.filter(|text| !text.is_empty()) {
                cx.write_to_clipboard(ClipboardItem::new_string(text));
            }
            cx.stop_propagation();
            return;
        }
        if primary_shortcut && key == "v" {
            let text = cx.read_from_clipboard().and_then(|item| item.text());
            if let (Some(text), Some(terminal)) = (text, &self.terminal) {
                terminal.paste(&text);
                self.dirty = true;
                cx.notify();
            }
            cx.stop_propagation();
            return;
        }

        let input = KeyInput {
            key,
            key_char: event.keystroke.key_char.as_deref(),
            ctrl: modifiers.control,
            alt: modifiers.alt,
            shift: modifiers.shift,
            meta: modifiers.platform,
        };
        if let Some(terminal) = &self.terminal {
            if terminal.send_key(&input) {
                self.dirty = true;
                cx.stop_propagation();
                cx.notify();
            }
        }
    }

    fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus_handle, cx);
        self.dragging = true;
        self.drag_anchor = self.input_position(event.position);
        if let (Some(anchor), Some(terminal)) = (self.drag_anchor, &self.terminal) {
            terminal.set_selection(anchor, anchor);
            self.dirty = true;
        }
        cx.notify();
    }

    fn on_mouse_move(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        if !self.dragging {
            return;
        }
        if !event.dragging() {
            self.on_mouse_up();
            return;
        }
        let Some(position) = self.input_position(event.position) else {
            return;
        };
        let Some(anchor) = self.drag_anchor else {
            return;
        };
        if let Some(terminal) = &self.terminal {
            terminal.set_selection(anchor, position);
            self.dirty = true;
            cx.notify();
        }
    }

    fn on_mouse_up(&mut self) {
        self.dragging = false;
        self.drag_anchor = None;
    }

    fn on_scroll(&mut self, event: &ScrollEvent, cx: &mut Context<Self>) {
        let lines = match event.delta {
            ScrollDelta::Lines(delta) => delta.y,
            ScrollDelta::Pixels(delta) => delta.y.as_f32() / self.cell_height.as_f32(),
        };
        let total = self.scroll_remainder + lines;
        let delta = total.trunc() as i32;
        self.scroll_remainder = total - delta as f32;
        if delta != 0 {
            if let Some(terminal) = &self.terminal {
                terminal.scroll(delta);
                self.dirty = true;
                cx.notify();
            }
        }
        cx.stop_propagation();
    }

    fn input_position(&self, position: Point<Pixels>) -> Option<(usize, usize)> {
        let bounds = self.bounds?;
        let snapshot = self.snapshot.as_ref()?;
        let x = (position.x - bounds.origin.x).as_f32();
        let y = (position.y - bounds.origin.y).as_f32();
        let col = (x / self.cell_width.as_f32()).floor().max(0.) as usize;
        let row = (y / self.cell_height.as_f32()).floor().max(0.) as usize;
        Some((
            col.min(snapshot.cols.saturating_sub(1)),
            row.min(snapshot.rows.saturating_sub(1)),
        ))
    }

    fn prepaint(&mut self, bounds: Bounds<Pixels>, window: &Window) -> Frame {
        self.bounds = Some(bounds);
        let theme = Theme::from_appearance(window.appearance());
        let palette = palette_from_theme(&theme);
        let font_size = px(theme.typography.ui_px(FONT_SIZE));
        if self.font_family.as_ref() != Some(&theme.typography.mono)
            || self.font_size != Some(font_size)
        {
            self.font_family = Some(theme.typography.mono.clone());
            self.font_size = Some(font_size);
            let (cell_width, cell_height) = measure_cell(window, &theme.typography);
            self.cell_width = cell_width;
            self.cell_height = cell_height;
            self.lines.clear();
            self.dirty = true;
        }
        let cell_width = self.cell_width;
        let cell_height = self.cell_height;
        let (cols, rows) = grid_size(bounds, cell_width, cell_height);

        if let Some(terminal) = self.terminal.as_ref() {
            if self.palette != Some(palette) {
                self.palette = Some(palette);
                terminal.set_palette(palette);
                self.dirty = true;
            }
            if terminal.resize(
                cols,
                rows,
                pixels_to_cells(cell_width),
                pixels_to_cells(cell_height),
            ) {
                self.dirty = true;
            }
            if self.dirty || self.snapshot.is_none() {
                self.snapshot = Some(terminal.snapshot(&palette));
                self.dirty = false;
            }
        }

        let background: Hsla = theme.colors.terminal_bg.into();
        let selection_color: Hsla = theme.colors.terminal_selection.into();
        let cursor_color: Hsla = theme.colors.terminal_cursor.into();
        let mut frame = Frame {
            origin: bounds.origin,
            cell_width,
            cell_height,
            background,
            selection_color,
            cursor_color,
            focused: self.focus_handle.is_focused(window),
            lines: Vec::new(),
            cursor: None,
        };
        let Some(snapshot) = self.snapshot.as_ref() else {
            return frame;
        };

        if self.lines.len() != rows {
            self.lines.resize_with(rows, CachedLine::default);
        }
        let row_count = rows.min(snapshot.rows);
        for row in 0..row_count {
            let cache = &mut self.lines[row];
            frame.lines.push(prepare_line(
                cache,
                snapshot,
                &palette,
                &theme.typography,
                font_size,
                row,
                window,
            ));
        }

        if let Some(cursor) = snapshot.cursor {
            let cell_index = cursor.row * snapshot.cols + cursor.col;
            if let Some(cell) = snapshot.cells.get(cell_index) {
                let glyph =
                    if frame.focused && cursor.shape == CursorShapeView::Block && cell.ch != ' ' {
                        let color: Hsla = rgb_hsla(cell.bg);
                        let text_run = TextRun {
                            len: cell.ch.len_utf8(),
                            font: mono_font(&theme.typography, cell.attrs.bold, cell.attrs.italic),
                            color,
                            background_color: None,
                            underline: None,
                            strikethrough: None,
                        };
                        Some(Arc::new(window.text_system().shape_line(
                            SharedString::from(cell.ch.to_string()),
                            font_size,
                            &[text_run],
                            None,
                        )))
                    } else {
                        None
                    };
                frame.cursor = Some(PreparedCursor {
                    row: cursor.row,
                    col: cursor.col,
                    width_cols: if cell.attrs.wide { 2 } else { 1 },
                    shape: cursor.shape,
                    glyph,
                });
            }
        }
        frame
    }
}

impl Render for Screen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::from_appearance(window.appearance());
        let prepaint_entity = cx.entity();
        let canvas = canvas(
            move |bounds, window, cx| {
                prepaint_entity.update(cx, |screen, _| screen.prepaint(bounds, window))
            },
            move |bounds, frame, window, cx| paint_frame(bounds, &frame, window, cx),
        )
        .size_full();

        let error = self.error.clone();
        let mut root = crate::terminal::view::screen(&theme)
            .track_focus(&self.focus_handle)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    this.on_mouse_down(event, window, cx);
                }),
            )
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                this.on_mouse_move(event, cx);
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _: &MouseUpEvent, _, _| {
                    this.on_mouse_up();
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _: &MouseUpEvent, _, _| {
                    this.on_mouse_up();
                }),
            )
            .on_scroll(cx.listener(|this, event: &ScrollEvent, _, cx| {
                this.on_scroll(event, cx);
            }))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                this.on_key_down(event, window, cx);
            }))
            .child(canvas);
        if let Some(error) = error {
            let on_restart = cx.listener(|this, _: &ClickEvent, window, cx| {
                this.restart_last(window, cx);
            });
            root = root.child(crate::terminal::view::error_overlay(&theme, &error, on_restart));
        }
        root
    }
}

#[derive(Default)]
struct CachedLine {
    runs: Vec<LineRun>,
    shaped: Vec<Arc<gpui::ShapedLine>>,
}

#[derive(Clone, PartialEq, Eq)]
struct LineRun {
    start_col: usize,
    text: String,
    fg: Rgb,
    bold: bool,
    italic: bool,
    underline: bool,
    strike: bool,
}

struct PreparedLine {
    row: usize,
    backgrounds: Vec<(usize, usize, Rgb)>,
    selections: Vec<(usize, usize)>,
    runs: Vec<PreparedRun>,
}

struct PreparedRun {
    start_col: usize,
    shaped: Arc<gpui::ShapedLine>,
}

struct PreparedCursor {
    row: usize,
    col: usize,
    width_cols: usize,
    shape: CursorShapeView,
    glyph: Option<Arc<gpui::ShapedLine>>,
}

struct Frame {
    origin: Point<Pixels>,
    cell_width: Pixels,
    cell_height: Pixels,
    background: Hsla,
    selection_color: Hsla,
    cursor_color: Hsla,
    focused: bool,
    lines: Vec<PreparedLine>,
    cursor: Option<PreparedCursor>,
}

fn prepare_line(
    cache: &mut CachedLine,
    snapshot: &Snapshot,
    palette: &Palette,
    typography: &Typography,
    font_size: Pixels,
    row: usize,
    window: &Window,
) -> PreparedLine {
    let runs = line_runs(snapshot, row);
    if cache.runs != runs {
        let text_system = window.text_system();
        let mut shaped = Vec::with_capacity(runs.len());
        for run in &runs {
            let color: Hsla = rgb_hsla(run.fg);
            let text_run = TextRun {
                len: run.text.len(),
                font: mono_font(typography, run.bold, run.italic),
                color,
                background_color: None,
                underline: run.underline.then(|| UnderlineStyle {
                    thickness: px(1.),
                    color: Some(color),
                    wavy: false,
                }),
                strikethrough: run.strike.then(|| StrikethroughStyle {
                    thickness: px(1.),
                    color: Some(color),
                }),
            };
            shaped.push(Arc::new(text_system.shape_line(
                SharedString::from(run.text.clone()),
                font_size,
                &[text_run],
                None,
            )));
        }
        cache.runs = runs;
        cache.shaped = shaped;
    }
    let runs = cache
        .runs
        .iter()
        .zip(&cache.shaped)
        .map(|(run, shaped)| PreparedRun {
            start_col: run.start_col,
            shaped: shaped.clone(),
        })
        .collect();
    PreparedLine {
        row,
        backgrounds: row_backgrounds(snapshot, palette, row),
        selections: row_selections(snapshot, row),
        runs,
    }
}

fn line_runs(snapshot: &Snapshot, row: usize) -> Vec<LineRun> {
    let cols = snapshot.cols;
    let base = row * cols;
    let mut runs = Vec::new();
    let mut current: Option<LineRun> = None;
    for col in 0..cols {
        let cell = &snapshot.cells[base + col];
        if cell.attrs.wide_spacer {
            continue;
        }
        let ch = cell.ch;
        // 宽字符的 fallback 字形宽度不等于两格，必须独立 shaping 并按起始列定位，
        // 否则同一 run 里后续字符会整体错位。
        if cell.attrs.wide {
            if let Some(run) = current.take().and_then(finish_run) {
                runs.push(run);
            }
            runs.push(LineRun {
                start_col: col,
                text: ch.to_string(),
                fg: cell.fg,
                bold: cell.attrs.bold,
                italic: cell.attrs.italic,
                underline: cell.attrs.underline,
                strike: cell.attrs.strikethrough,
            });
            continue;
        }
        let same_style = current.as_ref().is_some_and(|run| {
            run.fg == cell.fg
                && run.bold == cell.attrs.bold
                && run.italic == cell.attrs.italic
                && run.underline == cell.attrs.underline
                && run.strike == cell.attrs.strikethrough
        });
        if same_style {
            if let Some(run) = current.as_mut() {
                run.text.push(ch);
            }
            continue;
        }
        if let Some(run) = current.take().and_then(finish_run) {
            runs.push(run);
        }
        if ch == ' ' {
            continue;
        }
        current = Some(LineRun {
            start_col: col,
            text: ch.to_string(),
            fg: cell.fg,
            bold: cell.attrs.bold,
            italic: cell.attrs.italic,
            underline: cell.attrs.underline,
            strike: cell.attrs.strikethrough,
        });
    }
    if let Some(run) = current.take().and_then(finish_run) {
        runs.push(run);
    }
    runs
}

fn finish_run(mut run: LineRun) -> Option<LineRun> {
    let len = run.text.trim_end_matches(' ').len();
    if len == 0 {
        return None;
    }
    run.text.truncate(len);
    Some(run)
}

fn row_backgrounds(snapshot: &Snapshot, palette: &Palette, row: usize) -> Vec<(usize, usize, Rgb)> {
    let cols = snapshot.cols;
    let base = row * cols;
    let mut segments = Vec::new();
    let mut col = 0;
    while col < cols {
        let color = snapshot.cells[base + col].bg;
        if color == palette.background {
            col += 1;
            continue;
        }
        let start = col;
        col += 1;
        while col < cols && snapshot.cells[base + col].bg == color {
            col += 1;
        }
        segments.push((start, col, color));
    }
    segments
}

fn row_selections(snapshot: &Snapshot, row: usize) -> Vec<(usize, usize)> {
    let cols = snapshot.cols;
    let base = row * cols;
    let mut segments = Vec::new();
    let mut col = 0;
    while col < cols {
        if !snapshot.cells[base + col].attrs.selected {
            col += 1;
            continue;
        }
        let start = col;
        col += 1;
        while col < cols && snapshot.cells[base + col].attrs.selected {
            col += 1;
        }
        segments.push((start, col));
    }
    segments
}

fn paint_frame(bounds: Bounds<Pixels>, frame: &Frame, window: &mut Window, cx: &mut App) {
    window.paint_quad(fill(bounds, frame.background));
    let cell_width = frame.cell_width.as_f32();
    let cell_height = frame.cell_height.as_f32();
    for line in &frame.lines {
        let y = frame.origin.y + px(line.row as f32 * cell_height);
        for &(start, end, color) in &line.backgrounds {
            let x = frame.origin.x + px(start as f32 * cell_width);
            let width = px((end - start) as f32 * cell_width);
            let rect = Bounds {
                origin: point(x, y),
                size: size(width, frame.cell_height),
            };
            window.paint_quad(fill(rect, rgb_hsla(color)));
        }
        for &(start, end) in &line.selections {
            let x = frame.origin.x + px(start as f32 * cell_width);
            let width = px((end - start) as f32 * cell_width);
            let rect = Bounds {
                origin: point(x, y),
                size: size(width, frame.cell_height),
            };
            window.paint_quad(fill(rect, frame.selection_color));
        }
        for run in &line.runs {
            let x = frame.origin.x + px(run.start_col as f32 * cell_width);
            let _ = run.shaped.paint(
                point(x, y),
                frame.cell_height,
                TextAlign::Left,
                None,
                window,
                cx,
            );
        }
    }

    let Some(cursor) = &frame.cursor else {
        return;
    };
    let x = frame.origin.x + px(cursor.col as f32 * cell_width);
    let y = frame.origin.y + px(cursor.row as f32 * cell_height);
    let width = px(cursor.width_cols as f32 * cell_width);
    let rect = Bounds {
        origin: point(x, y),
        size: size(width, frame.cell_height),
    };
    match cursor.shape {
        CursorShapeView::Block if frame.focused => {
            window.paint_quad(fill(rect, frame.cursor_color));
            if let Some(glyph) = &cursor.glyph {
                let _ = glyph.paint(
                    point(x, y),
                    frame.cell_height,
                    TextAlign::Left,
                    None,
                    window,
                    cx,
                );
            }
        }
        CursorShapeView::Block | CursorShapeView::HollowBlock => {
            window.paint_quad(outline(rect, frame.cursor_color, BorderStyle::Solid));
        }
        CursorShapeView::Underline => {
            let thickness = px(2.);
            let bar = Bounds {
                origin: point(x, y + frame.cell_height - thickness),
                size: size(width, thickness),
            };
            window.paint_quad(fill(bar, frame.cursor_color));
        }
        CursorShapeView::Beam => {
            let thickness = px(2.);
            let bar = Bounds {
                origin: point(x, y),
                size: size(thickness, frame.cell_height),
            };
            window.paint_quad(fill(bar, frame.cursor_color));
        }
    }
}

fn palette_from_theme(theme: &Theme) -> Palette {
    let colors = &theme.colors;
    let mut ansi = [Rgb::default(); 16];
    for (index, color) in colors.terminal_ansi.iter().enumerate() {
        ansi[index] = terminal_rgb(*color);
    }
    Palette {
        foreground: terminal_rgb(colors.terminal_fg),
        background: terminal_rgb(colors.terminal_bg),
        cursor: terminal_rgb(colors.terminal_cursor),
        ansi,
    }
}

fn terminal_rgb(color: Rgba) -> Rgb {
    Rgb::new(
        (color.r * 255.).round() as u8,
        (color.g * 255.).round() as u8,
        (color.b * 255.).round() as u8,
    )
}

fn rgb_hsla(rgb: Rgb) -> Hsla {
    Rgba {
        r: rgb.r as f32 / 255.,
        g: rgb.g as f32 / 255.,
        b: rgb.b as f32 / 255.,
        a: 1.,
    }
    .into()
}

fn mono_font(typography: &Typography, bold: bool, italic: bool) -> Font {
    Font {
        weight: if bold {
            FontWeight::BOLD
        } else {
            FontWeight::NORMAL
        },
        style: if italic {
            FontStyle::Italic
        } else {
            FontStyle::Normal
        },
        ..typography.mono_font()
    }
}

fn measure_cell(window: &Window, typography: &Typography) -> (Pixels, Pixels) {
    let text_system = window.text_system();
    let font_id = text_system.resolve_font(&mono_font(typography, false, false));
    let width = text_system
        .ch_advance(font_id, px(typography.ui_px(FONT_SIZE)))
        .unwrap_or(px(typography.ui_px(8.)));
    let min_width = px(typography.ui_px(MIN_CELL_WIDTH));
    let width = if width < min_width { min_width } else { width };
    (width, px(typography.ui_px(LINE_HEIGHT)))
}

fn grid_size(bounds: Bounds<Pixels>, cell_width: Pixels, cell_height: Pixels) -> (usize, usize) {
    let cols = (bounds.size.width.as_f32() / cell_width.as_f32())
        .floor()
        .max(1.) as usize;
    let rows = (bounds.size.height.as_f32() / cell_height.as_f32())
        .floor()
        .max(1.) as usize;
    (cols, rows)
}

fn pixels_to_cells(value: Pixels) -> u16 {
    value.as_f32().round().clamp(1., u16::MAX as f32) as u16
}
