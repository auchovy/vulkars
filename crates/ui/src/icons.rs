// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 内嵌 SVG 图标：取自 Electron 的 icon symbol 与品牌字标。
//!
//! GPUI 把 SVG 栅格化为 alpha mask 后用 text_color 着色，路径里的
//! currentColor 不决定最终颜色。

use gpui::{Div, Rgba, Svg, div, prelude::*, px, svg};

/// 单色图标。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    LayoutLeftFull,
    NewOutlineArrowLeft,
    NewOutlineArrowRight,
    NewMonitor,
    Branch,
    LayoutRight,
    LayoutRightFull,
    NewPlus,
    RailInbox,
    RailHistory,
    RailLibrary,
    RailCompass,
    NewMagnifyingGlass,
    ArchiveBox,
    Locate,
    Bubble5,
    FolderOpen,
    NewChevronDown,
    Folder,
    NewOutlineDots,
    NewWindowAnalytics,
    NewOutlineCopy,
    OutlineQuote,
    Fork,
    Database,
    NewReset,
    NewCheck,
    Library,
    NewArrowUp,
    ArrowUndoDown,
    Stop,
    Gauge,
    AnswerConsole,
    ToolShell,
    OutlineHexagonalWarning,
    AnswerThinking,
    ToolEdit,
    ToolRead,
    ArrowDown,
    FolderAddLeft,
    OutlineWorktree,
    BranchOut,
    XmarkSmall,
    Globe,
    Terminal,
    FileDocument,
    CodeSlash,
    SpeechBubble,
    Edit,
    SettingsGear,
    Help,
    Archive,
    WindowMinimize,
    WindowMaximize,
    WindowRestore,
    WindowClose,
}

impl Icon {
    pub fn bytes(self) -> &'static [u8] {
        match self {
            Self::LayoutLeftFull => include_bytes!("icons/layout-left-full.svg"),
            Self::NewOutlineArrowLeft => include_bytes!("icons/new-outline-arrow-left.svg"),
            Self::NewOutlineArrowRight => include_bytes!("icons/new-outline-arrow-right.svg"),
            Self::NewMonitor => include_bytes!("icons/new-monitor.svg"),
            Self::Branch => include_bytes!("icons/branch.svg"),
            Self::LayoutRight => include_bytes!("icons/layout-right.svg"),
            Self::LayoutRightFull => include_bytes!("icons/layout-right-full.svg"),
            Self::NewPlus => include_bytes!("icons/new-plus.svg"),
            Self::RailInbox => include_bytes!("icons/rail-inbox.svg"),
            Self::RailHistory => include_bytes!("icons/rail-history.svg"),
            Self::RailLibrary => include_bytes!("icons/rail-library.svg"),
            Self::RailCompass => include_bytes!("icons/rail-compass.svg"),
            Self::NewMagnifyingGlass => include_bytes!("icons/new-magnifying-glass.svg"),
            Self::ArchiveBox => include_bytes!("icons/archive-box.svg"),
            Self::Locate => include_bytes!("icons/locate.svg"),
            Self::Bubble5 => include_bytes!("icons/bubble-5.svg"),
            Self::FolderOpen => include_bytes!("icons/folder-open.svg"),
            Self::NewChevronDown => include_bytes!("icons/new-chevron-down.svg"),
            Self::Folder => include_bytes!("icons/folder.svg"),
            Self::NewOutlineDots => include_bytes!("icons/new-outline-dots.svg"),
            Self::NewWindowAnalytics => include_bytes!("icons/new-window-analytics.svg"),
            Self::NewOutlineCopy => include_bytes!("icons/new-outline-copy.svg"),
            Self::OutlineQuote => include_bytes!("icons/outline-quote.svg"),
            Self::Fork => include_bytes!("icons/fork.svg"),
            Self::Database => include_bytes!("icons/database.svg"),
            Self::NewReset => include_bytes!("icons/new-reset.svg"),
            Self::NewCheck => include_bytes!("icons/new-check.svg"),
            Self::Library => include_bytes!("icons/library.svg"),
            Self::NewArrowUp => include_bytes!("icons/new-arrow-up.svg"),
            Self::ArrowUndoDown => include_bytes!("icons/arrow-undo-down.svg"),
            Self::Stop => include_bytes!("icons/stop.svg"),
            Self::Gauge => include_bytes!("icons/gauge.svg"),
            Self::AnswerConsole => include_bytes!("icons/answer-console.svg"),
            Self::ToolShell => include_bytes!("icons/tool-shell.svg"),
            Self::OutlineHexagonalWarning => include_bytes!("icons/outline-hexagonal-warning.svg"),
            Self::AnswerThinking => include_bytes!("icons/answer-thinking.svg"),
            Self::ToolEdit => include_bytes!("icons/tool-edit.svg"),
            Self::ToolRead => include_bytes!("icons/tool-read.svg"),
            Self::ArrowDown => include_bytes!("icons/arrow-down.svg"),
            Self::FolderAddLeft => include_bytes!("icons/folder-add-left.svg"),
            Self::OutlineWorktree => include_bytes!("icons/outline-worktree.svg"),
            Self::BranchOut => include_bytes!("icons/branch-out.svg"),
            Self::XmarkSmall => include_bytes!("icons/xmark-small.svg"),
            Self::Globe => include_bytes!("icons/globe.svg"),
            Self::Terminal => include_bytes!("icons/terminal.svg"),
            Self::FileDocument => include_bytes!("icons/file-document.svg"),
            Self::CodeSlash => include_bytes!("icons/code-slash.svg"),
            Self::SpeechBubble => include_bytes!("icons/speech-bubble.svg"),
            Self::Edit => include_bytes!("icons/edit.svg"),
            Self::SettingsGear => include_bytes!("icons/settings-gear.svg"),
            Self::Help => include_bytes!("icons/help.svg"),
            Self::Archive => include_bytes!("icons/archive.svg"),
            Self::WindowMinimize => include_bytes!("icons/window-minimize.svg"),
            Self::WindowMaximize => include_bytes!("icons/window-maximize.svg"),
            Self::WindowRestore => include_bytes!("icons/window-restore.svg"),
            Self::WindowClose => include_bytes!("icons/window-close.svg"),
        }
    }

    /// 以指定边长与颜色渲染图标。
    ///
    /// GPUI 的 SVG 不会继承父级 `text_color`，颜色必须显式传入，
    /// 否则该 SVG 会在绘制阶段被整体跳过。
    pub fn view(self, size: f32, color: Rgba) -> Svg {
        svg().data(self.bytes()).size(px(size)).text_color(color)
    }
}

pub const BRAND_WORDMARK_BYTES: &[u8] = include_bytes!("icons/brand-wordmark.svg");
const BRAND_WORDMARK_RATIO: f32 = 379.88 / 84.9;

/// 品牌字标：固定高度，宽度按原始比例缩放。
pub fn brand_wordmark(height: f32, color: Rgba) -> Svg {
    svg()
        .data(BRAND_WORDMARK_BYTES)
        .h(px(height))
        .w(px(height * BRAND_WORDMARK_RATIO))
        .text_color(color)
}

pub const BRAND_MARK_GLYPHS_BYTES: &[u8] = include_bytes!("icons/brand-mark-glyphs.svg");

/// 产品图标：红底圆角方块上的白色 VK 镂空。
/// GPUI 会把整张 SVG 渲染成单色 alpha mask，所以底色用圆角 div，
/// 只把字形路径单独作为白色 SVG 叠在上面。
pub fn brand_mark(size: f32, background: Rgba, foreground: Rgba) -> Div {
    div()
        .size(px(size))
        .flex_shrink_0()
        .rounded(px(size * 15. / 64.))
        .flex()
        .items_center()
        .justify_center()
        .bg(background)
        .child(
            svg()
                .data(BRAND_MARK_GLYPHS_BYTES)
                .size(px(size))
                .text_color(foreground),
        )
}
