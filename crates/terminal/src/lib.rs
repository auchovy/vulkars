// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 基于 `alacritty_terminal` 的终端引擎层。
//!
//! 本 crate 不依赖 GPUI：对外只暴露自有类型（[`Snapshot`]、[`CellView`]、
//! [`Palette`]、[`KeyInput`] 等），通过 [`tokio::sync::mpsc`] 把事件交给 UI。
//! PTY 读写与解析运行在 alacritty 的事件循环线程中。

mod colors;
mod input;

pub use colors::{Palette, Rgb};
pub use input::{KeyInput, encode_paste, key_to_bytes};

use std::borrow::Cow;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use alacritty_terminal::event::{Event, EventListener, WindowSize};
use alacritty_terminal::event_loop::{EventLoop, EventLoopSender, Msg};
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line, Point, Side};
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::{Config as TermConfig, RenderableContent, Term, TermMode};
use alacritty_terminal::tty;
use alacritty_terminal::vte::ansi::CursorShape;
use tokio::sync::mpsc::UnboundedSender;

/// 终端子进程启动参数。
#[derive(Clone, Debug)]
pub struct SpawnOptions {
    /// 指定 shell；`None` 使用登录环境里的默认 shell。
    pub shell: Option<Shell>,
    pub working_directory: Option<PathBuf>,
    pub cols: usize,
    pub rows: usize,
    pub cell_width: u16,
    pub cell_height: u16,
    pub scrolling_history: usize,
    pub palette: Palette,
    pub window_id: u64,
}

impl Default for SpawnOptions {
    fn default() -> Self {
        Self {
            shell: None,
            working_directory: None,
            cols: 80,
            rows: 24,
            cell_width: 8,
            cell_height: 16,
            scrolling_history: 10_000,
            palette: Palette::default(),
            window_id: 0,
        }
    }
}

/// 自定义 shell 程序与参数。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shell {
    pub program: String,
    pub args: Vec<String>,
}

/// 引擎向 UI 转发的终端事件。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TerminalEvent {
    /// 终端内容或光标有变化，需要重绘。
    Wakeup,
    /// 窗口标题变化；`None` 表示恢复默认标题。
    Title(Option<String>),
    /// 终端程序请求写入系统剪贴板（OSC 52）。
    ClipboardStore(String),
    /// 收到响铃。
    Bell,
    /// 子进程或事件循环已退出。
    Exit,
}

/// 启动或运行终端时可能出现的错误。
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("创建 PTY 失败：{0}")]
    Tty(#[from] std::io::Error),
    #[error("启动事件循环失败：{0}")]
    EventLoop(std::io::Error),
}

/// 终端当前生效的模式位。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modes {
    pub app_cursor: bool,
    pub bracketed_paste: bool,
    pub alt_screen: bool,
    pub show_cursor: bool,
}

/// 单元格上的渲染属性。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CellAttrs {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strikethrough: bool,
    /// 单元格是否落在当前选区内。
    pub selected: bool,
    /// 宽字符的主格；渲染时占两列。
    pub wide: bool,
    /// 宽字符的占位格；不单独绘制文字。
    pub wide_spacer: bool,
}

/// 已解析颜色的单个单元格；宽字符占位格与隐藏字符的 `ch` 为空格。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellView {
    pub ch: char,
    pub fg: Rgb,
    pub bg: Rgb,
    pub attrs: CellAttrs,
}

impl Default for CellView {
    fn default() -> Self {
        Self {
            ch: ' ',
            fg: Rgb::default(),
            bg: Rgb::default(),
            attrs: CellAttrs::default(),
        }
    }
}

/// 终端光标形状，与窗口系统无关。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CursorShapeView {
    Block,
    Underline,
    Beam,
    HollowBlock,
}

/// 光标在视口内的位置与形状。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CursorView {
    pub row: usize,
    pub col: usize,
    pub shape: CursorShapeView,
}

/// 某一时刻的终端渲染快照；`cells` 按行主序排列。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub cols: usize,
    pub rows: usize,
    pub cells: Vec<CellView>,
    pub cursor: Option<CursorView>,
    pub display_offset: usize,
    pub history_size: usize,
    pub modes: Modes,
}

/// 事件循环与终端共享的状态。
///
/// `EventLoopSender` 不是 `Sync`，放入互斥锁后在事件循环创建完成时回填。
struct Shared {
    events: UnboundedSender<TerminalEvent>,
    sender: Mutex<Option<EventLoopSender>>,
    window_size: Mutex<WindowSize>,
    palette: Mutex<Palette>,
}

impl Shared {
    fn write_to_pty(&self, bytes: Vec<u8>) {
        if bytes.is_empty() {
            return;
        }
        let sender = self.sender.lock().unwrap();
        if let Some(sender) = sender.as_ref() {
            let _ = sender.send(Msg::Input(Cow::Owned(bytes)));
        }
    }

    fn forward(&self, event: TerminalEvent) {
        let _ = self.events.send(event);
    }
}

/// alacritty 的事件代理：处理引擎内部应答，并把 UI 关心的事件转发出去。
#[derive(Clone)]
struct EventProxy {
    shared: Arc<Shared>,
}

impl EventListener for EventProxy {
    fn send_event(&self, event: Event) {
        match event {
            Event::Wakeup => self.shared.forward(TerminalEvent::Wakeup),
            Event::Title(title) => self.shared.forward(TerminalEvent::Title(Some(title))),
            Event::ResetTitle => self.shared.forward(TerminalEvent::Title(None)),
            Event::ClipboardStore(_, text) => {
                self.shared.forward(TerminalEvent::ClipboardStore(text));
            }
            Event::Bell => self.shared.forward(TerminalEvent::Bell),
            Event::Exit => self.shared.forward(TerminalEvent::Exit),
            Event::PtyWrite(text) => self.shared.write_to_pty(text.into_bytes()),
            Event::ClipboardLoad(_, formatter) => {
                // 第一版不回读系统剪贴板，按空内容应答。
                let text = formatter("");
                self.shared.write_to_pty(text.into_bytes());
            }
            Event::ColorRequest(index, formatter) => {
                let color = self.shared.palette.lock().unwrap().resolve_index(index);
                let text = formatter(color.to_vte());
                self.shared.write_to_pty(text.into_bytes());
            }
            Event::TextAreaSizeRequest(formatter) => {
                let size = *self.shared.window_size.lock().unwrap();
                let text = formatter(size);
                self.shared.write_to_pty(text.into_bytes());
            }
            Event::ChildExit(_) | Event::MouseCursorDirty | Event::CursorBlinkingChange => {}
        }
    }
}

/// 终端尺寸，满足 alacritty 的 `Dimensions` 约束。
struct TermDimensions {
    cols: usize,
    rows: usize,
}

impl Dimensions for TermDimensions {
    fn columns(&self) -> usize {
        self.cols
    }

    fn screen_lines(&self) -> usize {
        self.rows
    }

    // 与 alacritty 测试用 `TermSize` 一致：`Term::new`/`resize` 只读取
    // columns 与 screen_lines，历史容量由 `TermConfig::scrolling_history` 决定。
    fn total_lines(&self) -> usize {
        self.rows
    }
}

/// 终端核心状态；最后一个 [`Terminal`] 句柄释放时关闭 PTY 事件循环。
struct Core {
    term: Arc<FairMutex<Term<EventProxy>>>,
    shared: Arc<Shared>,
}

impl Drop for Core {
    fn drop(&mut self) {
        if let Some(sender) = self.shared.sender.lock().unwrap().as_ref() {
            let _ = sender.send(Msg::Shutdown);
        }
    }
}

/// 终端句柄：可克隆，内部共享终端状态与 PTY 事件循环通道。
#[derive(Clone)]
pub struct Terminal {
    core: Arc<Core>,
}

impl Terminal {
    /// 启动 PTY 子进程与事件循环；事件通过 `events` 送给 UI。
    pub fn spawn(
        options: SpawnOptions,
        events: UnboundedSender<TerminalEvent>,
    ) -> Result<Self, Error> {
        let cols = options.cols.max(1);
        let rows = options.rows.max(1);
        let window_size = WindowSize {
            num_lines: rows.min(u16::MAX as usize) as u16,
            num_cols: cols.min(u16::MAX as usize) as u16,
            cell_width: options.cell_width.max(1),
            cell_height: options.cell_height.max(1),
        };
        let shared = Arc::new(Shared {
            events,
            sender: Mutex::new(None),
            window_size: Mutex::new(window_size),
            palette: Mutex::new(options.palette),
        });
        let proxy = EventProxy {
            shared: shared.clone(),
        };
        let config = TermConfig {
            scrolling_history: options.scrolling_history,
            ..Default::default()
        };
        let term = Arc::new(FairMutex::new(Term::new(
            config,
            &TermDimensions { cols, rows },
            proxy.clone(),
        )));

        let mut env = HashMap::new();
        // 桌面进程启动时环境里通常没有 TERM，这里显式补齐。
        env.insert("TERM".to_string(), "xterm-256color".to_string());
        env.insert("COLORTERM".to_string(), "truecolor".to_string());
        let tty_options = tty::Options {
            shell: options
                .shell
                .map(|shell| tty::Shell::new(shell.program, shell.args)),
            working_directory: options.working_directory,
            drain_on_exit: true,
            env,
            ..Default::default()
        };
        let pty = tty::new(&tty_options, window_size, options.window_id)?;
        let event_loop =
            EventLoop::new(term.clone(), proxy, pty, true, false).map_err(Error::EventLoop)?;
        let sender = event_loop.channel();
        *shared.sender.lock().unwrap() = Some(sender);
        event_loop.spawn();

        Ok(Self {
            core: Arc::new(Core { term, shared }),
        })
    }

    /// 向 PTY 写入字节。
    pub fn write(&self, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        self.core.shared.write_to_pty(bytes.to_vec());
    }

    /// 发送一次按键；返回 `false` 表示该按键不写入终端。
    pub fn send_key(&self, input: &KeyInput<'_>) -> bool {
        let modes = self.modes();
        let Some(bytes) = key_to_bytes(input, &modes) else {
            return false;
        };
        self.write(&bytes);
        self.scroll_to_bottom();
        true
    }

    /// 粘贴文本；bracketed paste 模式下保留原始换行。
    pub fn paste(&self, text: &str) {
        let modes = self.modes();
        let bytes = encode_paste(text, modes.bracketed_paste);
        self.write(&bytes);
        self.scroll_to_bottom();
    }

    /// 更新终端行列数与单格像素尺寸，并同步给 PTY；返回尺寸是否变化。
    pub fn resize(&self, cols: usize, rows: usize, cell_width: u16, cell_height: u16) -> bool {
        let cols = cols.clamp(1, u16::MAX as usize);
        let rows = rows.clamp(1, u16::MAX as usize);
        let size = WindowSize {
            num_lines: rows as u16,
            num_cols: cols as u16,
            cell_width: cell_width.max(1),
            cell_height: cell_height.max(1),
        };
        let changed = {
            let mut current = self.core.shared.window_size.lock().unwrap();
            let changed = current.num_lines != size.num_lines
                || current.num_cols != size.num_cols
                || current.cell_width != size.cell_width
                || current.cell_height != size.cell_height;
            *current = size;
            changed
        };
        if !changed {
            return false;
        }

        {
            let mut term = self.core.term.lock();
            term.resize(TermDimensions { cols, rows });
        }
        if let Some(sender) = self.core.shared.sender.lock().unwrap().as_ref() {
            let _ = sender.send(Msg::Resize(size));
        }
        self.notify_wakeup();
        true
    }

    /// 按行滚动显示历史；正数向上查看更早内容。
    pub fn scroll(&self, delta: i32) {
        if delta == 0 {
            return;
        }
        {
            let mut term = self.core.term.lock();
            term.scroll_display(alacritty_terminal::grid::Scroll::Delta(delta));
        }
        self.notify_wakeup();
    }

    /// 滚动回底部（最新输出）。
    pub fn scroll_to_bottom(&self) {
        {
            let mut term = self.core.term.lock();
            term.scroll_display(alacritty_terminal::grid::Scroll::Bottom);
        }
        self.notify_wakeup();
    }

    /// 清空视口与历史，并把光标复位到左上角。
    pub fn clear(&self) {
        {
            let mut term = self.core.term.lock();
            term.selection = None;
            term.grid_mut().reset();
        }
        self.notify_wakeup();
    }

    /// 在视口坐标下设置简单选区，`anchor` 与 `head` 的先后顺序自动归一化。
    ///
    /// 选区两端都包含在内，单击时两端重合即选中该单元格。
    pub fn set_selection(&self, anchor: (usize, usize), head: (usize, usize)) {
        let mut term = self.core.term.lock();
        let anchor = viewport_point(&term, anchor.0, anchor.1);
        let head = viewport_point(&term, head.0, head.1);
        let (start, end) = if anchor <= head {
            (anchor, head)
        } else {
            (head, anchor)
        };
        let mut selection = Selection::new(SelectionType::Simple, start, Side::Left);
        selection.update(end, Side::Right);
        term.selection = Some(selection);
    }

    /// 返回当前选区的文本内容。
    pub fn selection_text(&self) -> Option<String> {
        self.core.term.lock().selection_to_string()
    }

    /// 返回当前生效的终端模式位。
    pub fn modes(&self) -> Modes {
        modes_from(term_mode(&self.core.term.lock()))
    }

    /// 更新用于颜色查询应答的调色板。
    pub fn set_palette(&self, palette: Palette) {
        *self.core.shared.palette.lock().unwrap() = palette;
    }

    /// 生成当前视口的渲染快照。
    pub fn snapshot(&self, palette: &Palette) -> Snapshot {
        snapshot_term(&self.core.term.lock(), palette)
    }

    fn notify_wakeup(&self) {
        let _ = self.core.shared.events.send(TerminalEvent::Wakeup);
    }
}

fn term_mode(term: &Term<EventProxy>) -> TermMode {
    *term.mode()
}

fn modes_from(mode: TermMode) -> Modes {
    Modes {
        app_cursor: mode.contains(TermMode::APP_CURSOR),
        bracketed_paste: mode.contains(TermMode::BRACKETED_PASTE),
        alt_screen: mode.contains(TermMode::ALT_SCREEN),
        show_cursor: mode.contains(TermMode::SHOW_CURSOR),
    }
}

fn viewport_point(term: &Term<EventProxy>, col: usize, row: usize) -> Point {
    let cols = term.columns();
    let rows = term.screen_lines();
    let col = col.min(cols.saturating_sub(1));
    let row = row.min(rows.saturating_sub(1));
    let display_offset = term.grid().display_offset() as i32;
    Point::new(Line(row as i32 - display_offset), Column(col))
}

fn snapshot_term(term: &Term<EventProxy>, palette: &Palette) -> Snapshot {
    let cols = term.columns();
    let rows = term.screen_lines();
    let RenderableContent {
        display_iter,
        selection,
        cursor,
        display_offset,
        mode,
        colors: _,
    } = term.renderable_content();

    let mut cells = Vec::with_capacity(cols * rows);
    for indexed in display_iter {
        let cell = indexed.cell;
        let flags = cell.flags;
        let wide_spacer =
            flags.intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER);
        let hidden = flags.contains(Flags::HIDDEN);
        let ch = if wide_spacer || hidden { ' ' } else { cell.c };

        let mut fg = palette.resolve(cell.fg);
        let mut bg = palette.resolve(cell.bg);
        if flags.contains(Flags::INVERSE) {
            std::mem::swap(&mut fg, &mut bg);
        }
        if flags.contains(Flags::DIM) {
            fg = fg.dim();
        }

        let point = indexed.point;
        let selected = selection.is_some_and(|range| {
            range.contains(point)
                || (flags.contains(Flags::WIDE_CHAR)
                    && range.contains(Point::new(point.line, point.column + 1)))
                || (flags.contains(Flags::WIDE_CHAR_SPACER)
                    && point.column.0 > 0
                    && range.contains(Point::new(point.line, Column(point.column.0 - 1))))
        });

        cells.push(CellView {
            ch,
            fg,
            bg,
            attrs: CellAttrs {
                bold: flags.contains(Flags::BOLD),
                italic: flags.contains(Flags::ITALIC),
                underline: flags.intersects(Flags::ALL_UNDERLINES),
                strikethrough: flags.contains(Flags::STRIKEOUT),
                selected,
                wide: flags.contains(Flags::WIDE_CHAR),
                wide_spacer,
            },
        });
    }
    // 显示迭代器在极端尺寸下可能少于 rows * cols，补成默认底色的空格。
    cells.resize(
        cols * rows,
        CellView {
            ch: ' ',
            fg: palette.foreground,
            bg: palette.background,
            attrs: CellAttrs::default(),
        },
    );

    let cursor = if mode.contains(TermMode::SHOW_CURSOR) && cursor.shape != CursorShape::Hidden {
        alacritty_terminal::term::point_to_viewport(display_offset, cursor.point)
            .filter(|point| point.line < rows && point.column.0 < cols)
            .map(|point| CursorView {
                row: point.line,
                col: point.column.0,
                shape: cursor_shape_view(cursor.shape),
            })
    } else {
        None
    };

    let history_size = term.grid().history_size();

    Snapshot {
        cols,
        rows,
        cells,
        cursor,
        display_offset,
        history_size,
        modes: modes_from(mode),
    }
}

fn cursor_shape_view(shape: CursorShape) -> CursorShapeView {
    match shape {
        CursorShape::Block | CursorShape::Hidden => CursorShapeView::Block,
        CursorShape::Underline => CursorShapeView::Underline,
        CursorShape::Beam => CursorShapeView::Beam,
        CursorShape::HollowBlock => CursorShapeView::HollowBlock,
    }
}
