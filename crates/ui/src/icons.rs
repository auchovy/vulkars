// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 内嵌 SVG 图标：取自 Electron 的 icon symbol 与品牌字标。
//!
//! GPUI 把 SVG 栅格化为 alpha mask 后用 text_color 着色，路径里的
//! currentColor 不决定最终颜色。

use gpui::{Div, Rgba, Svg, div, prelude::*, svg};
use theme::ui_rem;

/// 单色图标。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    LayoutLeftFull,
    NewOutlineArrowLeft,
    NewOutlineArrowRight,
    NewMonitor,
    Sun,
    Moon,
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
    NewChevronUp,
    NewChevronRight,
    Folder,
    NewOutlineDots,
    NewWindowAnalytics,
    NewOutlineCopy,
    OutlineQuote,
    Fork,
    Database,
    NewReset,
    Refresh,
    OutlineTrash,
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
    AnswerBrowse,
    AnswerContext,
    AnswerContextCode,
    AnswerContextDate,
    AnswerContextEnvironment,
    AnswerContextInstructions,
    AnswerContextLanguage,
    AnswerContextMcp,
    AnswerContextMemoryRules,
    AnswerContextModel,
    AnswerContextProject,
    AnswerContextReferences,
    AnswerContextSession,
    AnswerContextSkills,
    AnswerContextSystem,
    AnswerContextToolEconomy,
    AnswerContextTools,
    AnswerEdit,
    AnswerList,
    AnswerMemory,
    AnswerRead,
    AnswerSearch,
    AnswerSkill,
    AnswerSubagent,
    AnswerTool,
    AnswerWebSearch,
    ToolCreate,
    ToolDefault,
    ToolExperimentalImageGenerate,
    ToolFork,
    ToolGlob,
    ToolGrep,
    ToolKnowledgeSearch,
    ToolListMcpResources,
    ToolMemorySave,
    ToolModels,
    ToolPatch,
    ToolQuestion,
    ToolReadMcpResource,
    ToolRecall,
    ToolScheduleCreate,
    ToolScheduleDelete,
    ToolScheduleList,
    ToolSchedulePause,
    ToolScheduleResume,
    ToolSend,
    ToolSendinbox,
    ToolSessionMove,
    ToolSessionRename,
    ToolSessions,
    ToolSkill,
    ToolSubagent,
    ToolTodowrite,
    ToolTranscript,
    ToolWebfetch,
    ToolWebsearch,
    ToolWorktreeCreate,
    ToolWorktreeList,
    ToolWorktreeRemove,
    ToolWrite,
}

impl Icon {
    pub fn bytes(self) -> &'static [u8] {
        match self {
            Self::LayoutLeftFull => include_bytes!("icons/layout-left-full.svg"),
            Self::NewOutlineArrowLeft => include_bytes!("icons/new-outline-arrow-left.svg"),
            Self::NewOutlineArrowRight => include_bytes!("icons/new-outline-arrow-right.svg"),
            Self::NewMonitor => include_bytes!("icons/new-monitor.svg"),
            Self::Sun => include_bytes!("icons/sun.svg"),
            Self::Moon => include_bytes!("icons/moon.svg"),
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
            Self::NewChevronUp => include_bytes!("icons/new-chevron-up.svg"),
            Self::NewChevronRight => include_bytes!("icons/new-chevron-right.svg"),
            Self::Folder => include_bytes!("icons/folder.svg"),
            Self::NewOutlineDots => include_bytes!("icons/new-outline-dots.svg"),
            Self::NewWindowAnalytics => include_bytes!("icons/new-window-analytics.svg"),
            Self::NewOutlineCopy => include_bytes!("icons/new-outline-copy.svg"),
            Self::OutlineQuote => include_bytes!("icons/outline-quote.svg"),
            Self::Fork => include_bytes!("icons/fork.svg"),
            Self::Database => include_bytes!("icons/database.svg"),
            Self::NewReset => include_bytes!("icons/new-reset.svg"),
            Self::Refresh => include_bytes!("icons/refresh.svg"),
            Self::OutlineTrash => include_bytes!("icons/outline-trash.svg"),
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
            Self::AnswerBrowse => include_bytes!("icons/answer-browse.svg"),
            Self::AnswerContext => include_bytes!("icons/answer-context.svg"),
            Self::AnswerContextCode => include_bytes!("icons/answer-context-code.svg"),
            Self::AnswerContextDate => include_bytes!("icons/answer-context-date.svg"),
            Self::AnswerContextEnvironment => {
                include_bytes!("icons/answer-context-environment.svg")
            }
            Self::AnswerContextInstructions => {
                include_bytes!("icons/answer-context-instructions.svg")
            }
            Self::AnswerContextLanguage => include_bytes!("icons/answer-context-language.svg"),
            Self::AnswerContextMcp => include_bytes!("icons/answer-context-mcp.svg"),
            Self::AnswerContextMemoryRules => {
                include_bytes!("icons/answer-context-memory-rules.svg")
            }
            Self::AnswerContextModel => include_bytes!("icons/answer-context-model.svg"),
            Self::AnswerContextProject => include_bytes!("icons/answer-context-project.svg"),
            Self::AnswerContextReferences => include_bytes!("icons/answer-context-references.svg"),
            Self::AnswerContextSession => include_bytes!("icons/answer-context-session.svg"),
            Self::AnswerContextSkills => include_bytes!("icons/answer-context-skills.svg"),
            Self::AnswerContextSystem => include_bytes!("icons/answer-context-system.svg"),
            Self::AnswerContextToolEconomy => {
                include_bytes!("icons/answer-context-tool-economy.svg")
            }
            Self::AnswerContextTools => include_bytes!("icons/answer-context-tools.svg"),
            Self::AnswerEdit => include_bytes!("icons/answer-edit.svg"),
            Self::AnswerList => include_bytes!("icons/answer-list.svg"),
            Self::AnswerMemory => include_bytes!("icons/answer-memory.svg"),
            Self::AnswerRead => include_bytes!("icons/answer-read.svg"),
            Self::AnswerSearch => include_bytes!("icons/answer-search.svg"),
            Self::AnswerSkill => include_bytes!("icons/answer-skill.svg"),
            Self::AnswerSubagent => include_bytes!("icons/answer-subagent.svg"),
            Self::AnswerTool => include_bytes!("icons/answer-tool.svg"),
            Self::AnswerWebSearch => include_bytes!("icons/answer-web-search.svg"),
            Self::ToolCreate => include_bytes!("icons/tool-create.svg"),
            Self::ToolDefault => include_bytes!("icons/tool-default.svg"),
            Self::ToolExperimentalImageGenerate => {
                include_bytes!("icons/tool-experimental_image_generate.svg")
            }
            Self::ToolFork => include_bytes!("icons/tool-fork.svg"),
            Self::ToolGlob => include_bytes!("icons/tool-glob.svg"),
            Self::ToolGrep => include_bytes!("icons/tool-grep.svg"),
            Self::ToolKnowledgeSearch => include_bytes!("icons/tool-knowledge_search.svg"),
            Self::ToolListMcpResources => include_bytes!("icons/tool-list_mcp_resources.svg"),
            Self::ToolMemorySave => include_bytes!("icons/tool-memory_save.svg"),
            Self::ToolModels => include_bytes!("icons/tool-models.svg"),
            Self::ToolPatch => include_bytes!("icons/tool-patch.svg"),
            Self::ToolQuestion => include_bytes!("icons/tool-question.svg"),
            Self::ToolReadMcpResource => include_bytes!("icons/tool-read_mcp_resource.svg"),
            Self::ToolRecall => include_bytes!("icons/tool-recall.svg"),
            Self::ToolScheduleCreate => include_bytes!("icons/tool-schedule_create.svg"),
            Self::ToolScheduleDelete => include_bytes!("icons/tool-schedule_delete.svg"),
            Self::ToolScheduleList => include_bytes!("icons/tool-schedule_list.svg"),
            Self::ToolSchedulePause => include_bytes!("icons/tool-schedule_pause.svg"),
            Self::ToolScheduleResume => include_bytes!("icons/tool-schedule_resume.svg"),
            Self::ToolSend => include_bytes!("icons/tool-send.svg"),
            Self::ToolSendinbox => include_bytes!("icons/tool-sendinbox.svg"),
            Self::ToolSessionMove => include_bytes!("icons/tool-session_move.svg"),
            Self::ToolSessionRename => include_bytes!("icons/tool-session_rename.svg"),
            Self::ToolSessions => include_bytes!("icons/tool-sessions.svg"),
            Self::ToolSkill => include_bytes!("icons/tool-skill.svg"),
            Self::ToolSubagent => include_bytes!("icons/tool-subagent.svg"),
            Self::ToolTodowrite => include_bytes!("icons/tool-todowrite.svg"),
            Self::ToolTranscript => include_bytes!("icons/tool-transcript.svg"),
            Self::ToolWebfetch => include_bytes!("icons/tool-webfetch.svg"),
            Self::ToolWebsearch => include_bytes!("icons/tool-websearch.svg"),
            Self::ToolWorktreeCreate => include_bytes!("icons/tool-worktree_create.svg"),
            Self::ToolWorktreeList => include_bytes!("icons/tool-worktree_list.svg"),
            Self::ToolWorktreeRemove => include_bytes!("icons/tool-worktree_remove.svg"),
            Self::ToolWrite => include_bytes!("icons/tool-write.svg"),
        }
    }

    /// 按线上图标名（如 `answer-context`、`tool-shell`）解析内嵌图标。
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "answer-console" => Self::AnswerConsole,
            "answer-thinking" => Self::AnswerThinking,
            "answer-read" => Self::AnswerRead,
            "answer-edit" => Self::AnswerEdit,
            "answer-search" => Self::AnswerSearch,
            "answer-list" => Self::AnswerList,
            "answer-browse" => Self::AnswerBrowse,
            "answer-web-search" => Self::AnswerWebSearch,
            "answer-subagent" => Self::AnswerSubagent,
            "answer-skill" => Self::AnswerSkill,
            "answer-tool" => Self::AnswerTool,
            "answer-context" => Self::AnswerContext,
            "answer-memory" => Self::AnswerMemory,
            "answer-context-system" => Self::AnswerContextSystem,
            "answer-context-model" => Self::AnswerContextModel,
            "answer-context-tools" => Self::AnswerContextTools,
            "answer-context-code" => Self::AnswerContextCode,
            "answer-context-mcp" => Self::AnswerContextMcp,
            "answer-context-references" => Self::AnswerContextReferences,
            "answer-context-skills" => Self::AnswerContextSkills,
            "answer-context-instructions" => Self::AnswerContextInstructions,
            "answer-context-language" => Self::AnswerContextLanguage,
            "answer-context-tool-economy" => Self::AnswerContextToolEconomy,
            "answer-context-memory-rules" => Self::AnswerContextMemoryRules,
            "answer-context-date" => Self::AnswerContextDate,
            "answer-context-environment" => Self::AnswerContextEnvironment,
            "answer-context-project" => Self::AnswerContextProject,
            "answer-context-session" => Self::AnswerContextSession,
            "tool-default" => Self::ToolDefault,
            "tool-read" => Self::ToolRead,
            "tool-write" => Self::ToolWrite,
            "tool-edit" => Self::ToolEdit,
            "tool-patch" => Self::ToolPatch,
            "tool-glob" => Self::ToolGlob,
            "tool-grep" => Self::ToolGrep,
            "tool-shell" => Self::ToolShell,
            "tool-webfetch" => Self::ToolWebfetch,
            "tool-websearch" => Self::ToolWebsearch,
            "tool-experimental_image_generate" => Self::ToolExperimentalImageGenerate,
            "tool-sessions" => Self::ToolSessions,
            "tool-transcript" => Self::ToolTranscript,
            "tool-create" => Self::ToolCreate,
            "tool-send" => Self::ToolSend,
            "tool-sendinbox" => Self::ToolSendinbox,
            "tool-recall" => Self::ToolRecall,
            "tool-fork" => Self::ToolFork,
            "tool-subagent" => Self::ToolSubagent,
            "tool-question" => Self::ToolQuestion,
            "tool-todowrite" => Self::ToolTodowrite,
            "tool-skill" => Self::ToolSkill,
            "tool-knowledge_search" => Self::ToolKnowledgeSearch,
            "tool-memory_save" => Self::ToolMemorySave,
            "tool-session_rename" => Self::ToolSessionRename,
            "tool-session_move" => Self::ToolSessionMove,
            "tool-worktree_create" => Self::ToolWorktreeCreate,
            "tool-worktree_list" => Self::ToolWorktreeList,
            "tool-worktree_remove" => Self::ToolWorktreeRemove,
            "tool-models" => Self::ToolModels,
            "tool-list_mcp_resources" => Self::ToolListMcpResources,
            "tool-read_mcp_resource" => Self::ToolReadMcpResource,
            "tool-schedule_create" => Self::ToolScheduleCreate,
            "tool-schedule_list" => Self::ToolScheduleList,
            "tool-schedule_pause" => Self::ToolSchedulePause,
            "tool-schedule_resume" => Self::ToolScheduleResume,
            "tool-schedule_delete" => Self::ToolScheduleDelete,
            _ => return None,
        })
    }

    /// 以指定边长与颜色渲染图标；边长按界面字号换算，跟随字号缩放。
    ///
    /// GPUI 的 SVG 不会继承父级 `text_color`，颜色必须显式传入，
    /// 否则该 SVG 会在绘制阶段被整体跳过。
    pub fn view(self, size: f32, color: Rgba) -> Svg {
        svg()
            .data(self.bytes())
            .size(ui_rem(size))
            .text_color(color)
    }
}

pub const BRAND_WORDMARK_BYTES: &[u8] = include_bytes!("icons/brand-wordmark.svg");
const BRAND_WORDMARK_RATIO: f32 = 379.88 / 84.9;

/// 品牌字标：固定高度，宽度按原始比例缩放；高度按界面字号换算。
pub fn brand_wordmark(height: f32, color: Rgba) -> Svg {
    svg()
        .data(BRAND_WORDMARK_BYTES)
        .h(ui_rem(height))
        .w(ui_rem(height * BRAND_WORDMARK_RATIO))
        .text_color(color)
}

pub const BRAND_MARK_GLYPHS_BYTES: &[u8] = include_bytes!("icons/brand-mark-glyphs.svg");

/// 产品图标：红底圆角方块上的白色 VK 镂空；尺寸按界面字号换算。
/// GPUI 会把整张 SVG 渲染成单色 alpha mask，所以底色用圆角 div，
/// 只把字形路径单独作为白色 SVG 叠在上面。
pub fn brand_mark(size: f32, background: Rgba, foreground: Rgba) -> Div {
    div()
        .size(ui_rem(size))
        .flex_shrink_0()
        .rounded(ui_rem(size * 15. / 64.))
        .flex()
        .items_center()
        .justify_center()
        .bg(background)
        .child(
            svg()
                .data(BRAND_MARK_GLYPHS_BYTES)
                .size(ui_rem(size))
                .text_color(foreground),
        )
}
