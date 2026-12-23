// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use gpui::Rgba;

/// 主题配色 token 集合，具体数值由各主题的 [`ThemeDefinition`](crate::ThemeDefinition) 提供。
#[derive(Clone, Copy)]
pub struct Colors {
    /// --v2-background-bg-base：回答页正文
    pub main_bg: Rgba,
    /// --v2-background-bg-layer-01：回答页顶部标题栏
    pub titlebar_bg: Rgba,
    /// --v2-background-bg-deep：导航侧边栏
    pub sidebar_bg: Rgba,
    /// --v2-background-bg-layer-02：选中项与输入卡片
    pub raised_bg: Rgba,
    /// --v2-replica-hover：列表行悬停
    pub hover_bg: Rgba,
    /// --v2-background-bg-layer-03：工具栏按钮底与按下态
    pub active_bg: Rgba,
    /// --v2-background-bg-layer-04：发送按钮
    pub send_bg: Rgba,
    /// --v2-text-text-base：正文主色
    pub text_base: Rgba,
    /// --v2-replica-text-main：正文与列表主文字（浅色 #242424，深色 #fafafa）
    pub text_main: Rgba,
    /// 正文与列表行的次级色；浅色取 --v2-replica-text-primary (#3a3e3f)，
    /// 深色该 token 回落到 --v2-text-text-base (#fafafa)
    pub text_row: Rgba,
    /// --v2-text-text-muted
    pub text_secondary: Rgba,
    /// --v2-text-text-faint
    pub text_muted: Rgba,
    /// --v2-replica-border
    pub hairline: Rgba,
    /// --v2-state-fg-info：流式光标与输出中的状态点
    pub accent: Rgba,
    /// --v2-state-fg-success：输出完成后的状态点
    pub success: Rgba,
    /// --v2-material-surface-strong：弹出菜单底色（没有合成器模糊，取不透明近似）
    pub menu_bg: Rgba,
    /// --v2-border-border-base：菜单外描边
    pub menu_border: Rgba,
    /// --v2-border-border-muted：菜单分隔线
    pub menu_separator: Rgba,
    /// --v2-overlay-simple-overlay-hover：菜单行悬停
    pub menu_item_hover: Rgba,
    /// --v2-replica-text-secondary：标题栏菜单文字
    pub menu_bar_text: Rgba,
    /// --text-weak：菜单快捷键
    pub text_weak: Rgba,
    /// --color-icon-secondary：标题栏图标
    pub icon_secondary: Rgba,
    /// --color-icon-primary：标题栏图标悬停
    pub icon_primary: Rgba,
    /// --v2-grey-100：纸面按钮底色（浅色与深色都保持 #fafafa）
    pub paper_bg: Rgba,
    /// 纸面按钮悬停色：88% grey-100 混 12% grey-1000 的合成结果
    pub paper_hover_bg: Rgba,
    /// 主按钮底色：浅色 --v2-background-bg-contrast，深色按钮覆盖 --v2-grey-100
    pub contrast_bg: Rgba,
    /// 主按钮悬停底色（--v2-overlay-simple-overlay-contrast-hover 叠加后的合成色）
    pub contrast_hover_bg: Rgba,
    /// 主按钮文字：浅色 --v2-text-text-contrast (#ffffff)，深色 --v2-grey-1100 (#161616)
    pub contrast_fg: Rgba,
    /// --v2-background-bg-accent（--v2-blue-600）
    pub accent_bg: Rgba,
    /// --v2-state-fg-danger
    pub danger: Rgba,
    /// 中性按钮底色：浅色 --v2-grey-100，深色覆盖 --v2-grey-800
    pub neutral_bg: Rgba,
    /// 中性按钮悬停底色：浅色合成 #e0e0e0，深色 --v2-grey-700
    pub neutral_hover_bg: Rgba,
    /// 中性按钮文字：浅色 --v2-grey-1000，深色 --v2-text-text-base
    pub neutral_fg: Rgba,
    /// --v2-overlay-simple-overlay-hover
    pub overlay_hover: Rgba,
    /// --v2-overlay-simple-overlay-pressed
    pub overlay_pressed: Rgba,
    /// 弹窗遮罩：浅色 20% 黑，深色 50% 黑
    pub scrim: Rgba,
    /// --v2-border-border-muted
    pub border_muted: Rgba,
    /// --v2-border-border-base
    pub border_base: Rgba,
    /// --v2-border-border-strong
    pub border_strong: Rgba,
    /// 复选框未选中态底色：控件灰底
    pub field_bg: Rgba,
    /// 滚动条拇指：浅色暖黑 28% 透明，深色 24% 白
    pub scrollbar_thumb: Rgba,
    /// 滚动条拇指悬停与拖动：浅色暖黑 48% 透明，深色 42% 白
    pub scrollbar_thumb_active: Rgba,
    /// --v2-system-accent：复选框选中底色
    pub system_accent: Rgba,
    /// --v2-system-accent-hover
    pub system_accent_hover: Rgba,
    /// 文本选区背景：--v2-system-accent 以 30% 不透明度叠加
    pub text_selection: Rgba,
    /// --v2-grey-50：强调色上的前景与勾选标记
    pub on_accent: Rgba,
    /// 开关关闭态滑块底色：--v2-grey-200
    pub switch_thumb: Rgba,
    /// 开关开启态滑块底色：--v2-grey-300
    pub switch_thumb_on: Rgba,
    /// 分段控件轨道：浅色暖黑 8% 透明，深色 6% 白
    pub segmented_track: Rgba,
    /// 分段控件选中滑块：浅色 raised_bg 米白，深色 14% 白
    pub segmented_pill: Rgba,
    /// 分段控件未选中项悬停：浅色暖黑 5% 透明，深色 4% 白
    pub segmented_hover: Rgba,
    /// --v2-replica-hover-strong：导航栏行悬停
    pub hover_strong: Rgba,
    /// --v2-replica-divider：标题栏底线与徽章分隔线
    pub divider: Rgba,
    /// --v2-replica-text-tertiary：未选中的视图标签
    pub text_tertiary: Rgba,
    /// --v2-replica-sidebar-text-secondary：导航栏主文字
    pub sidebar_text: Rgba,
    /// --v2-replica-sidebar-text-tertiary：版本胶囊等弱文字
    pub sidebar_text_tertiary: Rgba,
    /// --v2-replica-sidebar-icon-secondary：导航栏图标
    pub sidebar_icon: Rgba,
    /// --v2-icon-icon-accent：激活项目的文件夹图标
    pub icon_accent: Rgba,
    /// --v2-icon-icon-faint：路径分隔斜杠等淡色图标
    pub icon_faint: Rgba,
    /// --v2-brand-logo：品牌红
    pub brand_logo: Rgba,
    /// --v2-brand-logo-on：品牌红上的前景
    pub brand_on: Rgba,
    /// --v2-background-bg-inverse：新会话按钮底色
    pub inverse_bg: Rgba,
    /// 新会话按钮悬停色（叠加 contrast-hover 覆盖层后的合成色）
    pub inverse_hover_bg: Rgba,
    /// --v2-text-text-inverse：新会话按钮文字
    pub inverse_fg: Rgba,
    /// --v2-state-fg-warning：离线状态点
    pub warning: Rgba,
    /// --v2-explore-tone-0..7：目录条目标识色（品牌调色板，不随主题变化）
    pub brand_tone: [Rgba; 8],
    /// 上下文预算拆分的五段配色：系统提示词（--v2-blue-600）。
    pub chart_system: Rgba,
    /// 上下文预算：对话历史（green-600 55% 与 cyan-700 的 oklab 混合）。
    pub chart_history: Rgba,
    /// 上下文预算：工具结果（--v2-orange-500）。
    pub chart_tools: Rgba,
    /// 上下文预算：输出预留（--v2-purple-500）。
    pub chart_output: Rgba,
    /// 上下文预算：安全余量（--v2-grey-700）。
    pub chart_safety: Rgba,
    /// --v2-answer-ink：回答正文主色
    pub answer_ink: Rgba,
    /// --v2-answer-ink-secondary：过程行标题
    pub answer_ink_secondary: Rgba,
    /// --v2-answer-ink-tertiary：运行状态与树形行
    pub answer_ink_tertiary: Rgba,
    /// --answer-surface：工具 IO 卡片表面（浅色 layer-02，深色 layer-01）
    pub answer_surface: Rgba,
    /// --v2-answer-guide：回答页树形分支引导线
    pub answer_guide: Rgba,
    /// --v2-user-bubble-bg：用户消息气泡底色
    pub user_bubble_bg: Rgba,
    /// --v2-code-ink：代码块文字
    pub code_ink: Rgba,
    /// --v2-code-inline-ink：行内代码文字
    pub code_inline_ink: Rgba,
    /// --markdown-inline-code-surface：行内代码底色
    pub inline_code_bg: Rgba,
    /// --markdown-code-block-surface：代码块底色
    pub code_block_bg: Rgba,
    /// --v2-quote-highlight-bg：时间线选区高亮
    pub quote_highlight_bg: Rgba,
    /// --v2-text-text-accent：链接文字
    pub text_accent: Rgba,
    /// 终端背景：--v2-background-bg-base（来源：packages/gui-plugins/src/terminal/terminal.tsx）
    pub terminal_bg: Rgba,
    /// 终端前景：--text-stronger（来源同上）
    pub terminal_fg: Rgba,
    /// 终端光标：与前景一致
    pub terminal_cursor: Rgba,
    /// 终端选区：前景色 20%（浅色）/ 25%（深色）透明（来源同上）
    pub terminal_selection: Rgba,
    /// 终端 ANSI 16 色：VS Code Light+ / Dark+ 默认终端调色板
    pub terminal_ansi: [Rgba; 16],
}
