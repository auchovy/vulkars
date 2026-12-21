// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use gpui::{BoxShadow, Pixels, Rgba, WindowAppearance, px, rgb, rgba};

/// Vulkara 配色，取自 packages/ui/src/styles/tokens/theme.css 的语义 token。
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
    /// --v2-avatar-bg-blue
    pub avatar_bg: Rgba,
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
    /// --v2-border-border-focus（--v2-blue-500）
    pub border_focus: Rgba,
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
    /// 分段控件轨道：浅色 --v2-alpha-light-30，深色 grey-1100 36% 透明
    pub segmented_track: Rgba,
    /// 分段控件选中滑块：浅色 --v2-alpha-light-70，深色 --v2-alpha-light-16
    pub segmented_pill: Rgba,
    /// 分段控件未选中项悬停：浅色 --v2-alpha-light-30，深色 --v2-alpha-light-8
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
    /// --v2-answer-ink：回答正文主色
    pub answer_ink: Rgba,
    /// --v2-answer-ink-secondary：过程行标题
    pub answer_ink_secondary: Rgba,
    /// --v2-answer-ink-tertiary：运行状态与树形行
    pub answer_ink_tertiary: Rgba,
    /// --v2-answer-guide：步骤树连接线
    pub answer_guide: Rgba,
    /// --answer-surface：工具 IO 卡片表面（浅色 layer-02，深色 layer-01）
    pub answer_surface: Rgba,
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

impl Colors {
    pub fn light() -> Self {
        Self {
            main_bg: rgb(0xf9f6f0),
            titlebar_bg: rgb(0xf2ede3),
            sidebar_bg: rgb(0xf4f2ec),
            raised_bg: rgb(0xfffbf5),
            hover_bg: rgba(0x2c22180d),
            active_bg: rgb(0xf3efe6),
            send_bg: rgb(0xe5decf),
            text_base: rgb(0x161616),
            text_main: rgb(0x242424),
            text_row: rgb(0x3a3e3f),
            text_secondary: rgb(0x5c5c5c),
            text_muted: rgb(0x808080),
            hairline: rgba(0x7a5a322e),
            accent: rgb(0x3250df),
            success: rgb(0x198b43),
            avatar_bg: rgb(0x3250df),
            menu_bg: rgb(0xfcf9f3),
            menu_border: rgba(0x0000001a),
            menu_separator: rgba(0x00000014),
            menu_item_hover: rgba(0x0000000a),
            menu_bar_text: rgb(0x858585),
            text_weak: rgb(0x8f8f8f),
            icon_secondary: rgb(0x858b89),
            icon_primary: rgb(0x383c3d),
            paper_bg: rgb(0xfafafa),
            paper_hover_bg: rgb(0xe0e0e0),
            contrast_bg: rgb(0x242424),
            contrast_hover_bg: rgb(0x3f3f3f),
            contrast_fg: rgb(0xffffff),
            accent_bg: rgb(0x3b5cf6),
            danger: rgb(0xb82d35),
            neutral_bg: rgb(0xfafafa),
            neutral_hover_bg: rgb(0xe0e0e0),
            neutral_fg: rgb(0x242424),
            overlay_hover: rgba(0x0000000a),
            overlay_pressed: rgba(0x00000014),
            scrim: rgba(0x00000033),
            border_muted: rgba(0x00000014),
            border_base: rgba(0x0000001a),
            border_strong: rgba(0x00000033),
            border_focus: rgb(0x7698fd),
            system_accent: rgb(0x007aff),
            system_accent_hover: rgb(0x0063d1),
            text_selection: rgba(0x007aff4d),
            on_accent: rgb(0xffffff),
            switch_thumb: rgb(0xf2f2f2),
            switch_thumb_on: rgb(0xeeeeee),
            segmented_track: rgba(0xffffff4d),
            segmented_pill: rgba(0xffffffb2),
            segmented_hover: rgba(0xffffff4d),
            hover_strong: rgba(0x2c22180f),
            divider: rgba(0x7a5a3217),
            text_tertiary: rgb(0x999999),
            sidebar_text: rgb(0x666666),
            sidebar_text_tertiary: rgb(0x8a8a8a),
            sidebar_icon: rgb(0x8a8a8a),
            icon_accent: rgb(0x3b5cf6),
            icon_faint: rgb(0xaeaeae),
            brand_logo: rgb(0xd2442b),
            brand_on: rgb(0xffffff),
            inverse_bg: rgb(0x161616),
            inverse_hover_bg: rgb(0x323232),
            inverse_fg: rgb(0xffffff),
            warning: rgb(0xcb9f34),
            brand_tone: [
                rgb(0x2f66d0),
                rgb(0x5b46d9),
                rgb(0x2b7a4b),
                rgb(0xc47a12),
                rgb(0x0f8f8a),
                rgb(0xc04a5c),
                rgb(0x4a5568),
                rgb(0xa03bd6),
            ],
            answer_ink: rgb(0x0f1115),
            answer_ink_secondary: rgb(0x61666b),
            answer_ink_tertiary: rgb(0x81858c),
            answer_guide: rgba(0x81858c73),
            answer_surface: rgb(0xfffbf5),
            user_bubble_bg: rgb(0xe8f3fe),
            code_ink: rgb(0x1a1a1a),
            code_inline_ink: rgb(0x3a3a3a),
            inline_code_bg: rgba(0x1616160e),
            code_block_bg: rgba(0x1616160a),
            quote_highlight_bg: rgba(0x22388f1a),
            text_accent: rgb(0x3b5cf6),
            terminal_bg: rgb(0xf9f6f0),
            terminal_fg: rgb(0x171717),
            terminal_cursor: rgb(0x171717),
            terminal_selection: rgba(0x17171733),
            terminal_ansi: [
                rgb(0x000000),
                rgb(0xcd3131),
                rgb(0x00bc00),
                rgb(0x949800),
                rgb(0x0451a5),
                rgb(0xbc05bc),
                rgb(0x0598bc),
                rgb(0x555555),
                rgb(0x666666),
                rgb(0xcd3131),
                rgb(0x14ce14),
                rgb(0xb5ba00),
                rgb(0x0451a5),
                rgb(0xbc05bc),
                rgb(0x0598bc),
                rgb(0xa5a5a5),
            ],
        }
    }

    pub fn dark() -> Self {
        Self {
            main_bg: rgb(0x191919),
            titlebar_bg: rgb(0x202020),
            sidebar_bg: rgb(0x232323),
            raised_bg: rgb(0x2d2d2d),
            hover_bg: rgba(0xfff4eb14),
            active_bg: rgb(0x383838),
            send_bg: rgb(0x4a4a4a),
            text_base: rgb(0xfafafa),
            text_main: rgb(0xfafafa),
            text_row: rgb(0xfafafa),
            text_secondary: rgb(0xaeaeae),
            text_muted: rgb(0x808080),
            hairline: rgba(0xfff4eb1a),
            accent: rgb(0x7698fd),
            success: rgb(0x6bd586),
            avatar_bg: rgb(0x263fa9),
            menu_bg: rgb(0x272727),
            menu_border: rgba(0xffffff1a),
            menu_separator: rgba(0xffffff14),
            menu_item_hover: rgba(0xffffff0f),
            menu_bar_text: rgb(0xaeaeae),
            text_weak: rgb(0x707070),
            icon_secondary: rgb(0x808080),
            icon_primary: rgb(0xdbdbdb),
            paper_bg: rgb(0xfafafa),
            paper_hover_bg: rgb(0xe0e0e0),
            contrast_bg: rgb(0xfafafa),
            contrast_hover_bg: rgb(0xbebebe),
            contrast_fg: rgb(0x161616),
            accent_bg: rgb(0x3b5cf6),
            danger: rgb(0xf17471),
            neutral_bg: rgb(0x3a3a3a),
            neutral_hover_bg: rgb(0x5c5c5c),
            neutral_fg: rgb(0xfafafa),
            overlay_hover: rgba(0xffffff0f),
            overlay_pressed: rgba(0xffffff1a),
            scrim: rgba(0x00000080),
            border_muted: rgba(0xffffff14),
            border_base: rgba(0xffffff1a),
            border_strong: rgba(0xffffff33),
            border_focus: rgb(0x7698fd),
            system_accent: rgb(0x0a84ff),
            system_accent_hover: rgb(0x409cff),
            text_selection: rgba(0x0a84ff4d),
            on_accent: rgb(0xffffff),
            switch_thumb: rgb(0xf2f2f2),
            switch_thumb_on: rgb(0xeeeeee),
            segmented_track: rgba(0x1616165c),
            segmented_pill: rgba(0xffffff29),
            segmented_hover: rgba(0xffffff14),
            hover_strong: rgba(0xfff4eb14),
            divider: rgba(0xfff4eb17),
            text_tertiary: rgb(0x808080),
            sidebar_text: rgb(0xc2c2c2),
            sidebar_text_tertiary: rgb(0x8f8f8f),
            sidebar_icon: rgb(0x8f8f8f),
            icon_accent: rgb(0xa2bcff),
            icon_faint: rgb(0x5c5c5c),
            brand_logo: rgb(0xd2442b),
            brand_on: rgb(0xffffff),
            inverse_bg: rgb(0xffffff),
            inverse_hover_bg: rgb(0xc2c2c2),
            inverse_fg: rgb(0x161616),
            warning: rgb(0xf2cf76),
            brand_tone: [
                rgb(0x2f66d0),
                rgb(0x5b46d9),
                rgb(0x2b7a4b),
                rgb(0xc47a12),
                rgb(0x0f8f8a),
                rgb(0xc04a5c),
                rgb(0x4a5568),
                rgb(0xa03bd6),
            ],
            answer_ink: rgb(0xf9fafb),
            answer_ink_secondary: rgb(0xcfd3d6),
            answer_ink_tertiary: rgb(0xadb2b8),
            answer_guide: rgba(0xadb2b842),
            answer_surface: rgb(0x202020),
            user_bubble_bg: rgb(0x2d2d2d),
            code_ink: rgb(0xeeeeee),
            code_inline_ink: rgb(0xeeeeee),
            inline_code_bg: rgba(0xfafafa14),
            code_block_bg: rgb(0x232323),
            quote_highlight_bg: rgba(0xa2bcff40),
            text_accent: rgb(0xa2bcff),
            terminal_bg: rgb(0x191919),
            terminal_fg: rgb(0xededed),
            terminal_cursor: rgb(0xededed),
            terminal_selection: rgba(0xededed40),
            terminal_ansi: [
                rgb(0x000000),
                rgb(0xcd3131),
                rgb(0x0dbc79),
                rgb(0xe5e510),
                rgb(0x2472c8),
                rgb(0xbc3fbc),
                rgb(0x11a8cd),
                rgb(0xe5e5e5),
                rgb(0x666666),
                rgb(0xf14c4c),
                rgb(0x23d18b),
                rgb(0xf5f543),
                rgb(0x3b8eea),
                rgb(0xd670d6),
                rgb(0x29b8db),
                rgb(0xe5e5e5),
            ],
        }
    }
}

/// 布局尺寸与关键高度，对应 Vulkara 的 v6 workbench 尺寸 token。
#[derive(Clone, Copy)]
pub struct Layout {
    /// replica.css：导航侧边栏宽度
    pub sidebar_width: Pixels,
    /// replica.css：右侧面板宽度
    pub side_panel_width: Pixels,
    /// replica.css：顶部标题栏高度
    pub titlebar_height: Pixels,
    /// replica.css：对话正文最大宽度
    pub conversation_max_width: Pixels,
    /// replica.css：侧边栏列表行高度
    pub sidebar_row_height: Pixels,
    /// replica.css：侧边栏新建对话行高度
    pub sidebar_new_chat_height: Pixels,
    /// replica.css：侧边栏搜索框高度
    pub sidebar_search_height: Pixels,
    /// replica.css：分组标题高度
    pub section_height: Pixels,
    /// replica.css：输入区高度
    pub composer_height: Pixels,
    /// index.css .desktop-app-menu-bar：菜单最小宽度
    pub menu_min_width: Pixels,
    /// index.css .desktop-app-menu-bar：菜单最大宽度（CSS 另含 calc(100vw - 24px) 约束）
    pub menu_max_width: Pixels,
    /// index.css .desktop-app-menu-bar：菜单内边距
    pub menu_padding: Pixels,
    /// menu.css：菜单项高度
    pub menu_item_height: Pixels,
    /// menu.css：菜单项圆角（--radius-md: 8px）
    pub menu_item_radius: Pixels,
    /// menu.css：菜单项左右内边距
    pub menu_item_padding: Pixels,
    /// menu.css：菜单面板圆角（--radius-popover: 12px）
    pub menu_radius: Pixels,
    /// docs/client-architecture.md §3.6：菜单触发按钮高度
    pub menu_trigger_height: Pixels,
    /// replica.css：会话标题栏基准高度（Windows caption strip 40px）
    pub titlebar_base_height: Pixels,
    /// replica.css：会话视图标签行高度
    pub titlebar_views_height: Pixels,
    /// replica.css：Windows 工作区面板头部高度（标题带 + 视图标签行）
    pub panel_head_height: Pixels,
    /// replica.css：会话标题栏总高度（标题行 + 间隔 + 视图标签行）
    pub titlebar_session_height: Pixels,
    /// replica.css：会话内容与输入区最大宽度
    pub session_max_width: Pixels,
    /// replica.css：导航栏一级项高度
    pub sidebar_primary_row_height: Pixels,
    /// replica.css：导航栏底部账户行高度
    pub sidebar_footer_height: Pixels,
    /// replica.css：项目子会话缩进
    pub sidebar_child_indent: Pixels,
    /// replica.css：输入区底部工具栏高度
    pub composer_toolbar_height: Pixels,
    /// replica.css：行圆角（--radius-row）
    pub radius_row: Pixels,
    /// replica.css：卡片圆角（--radius-card）
    pub radius_card: Pixels,
    /// replica.css：输入卡片圆角（--radius-composer）
    pub radius_composer: Pixels,
}

impl Default for Layout {
    fn default() -> Self {
        Self {
            sidebar_width: px(280.),
            side_panel_width: px(320.),
            titlebar_height: px(48.),
            conversation_max_width: px(650.),
            sidebar_row_height: px(29.),
            sidebar_new_chat_height: px(36.),
            sidebar_search_height: px(29.),
            section_height: px(25.),
            composer_height: px(88.),
            menu_min_width: px(180.),
            menu_max_width: px(360.),
            menu_padding: px(4.),
            menu_item_height: px(30.),
            menu_item_radius: px(8.),
            menu_item_padding: px(8.),
            menu_radius: px(12.),
            menu_trigger_height: px(28.),
            titlebar_base_height: px(40.),
            titlebar_views_height: px(26.),
            panel_head_height: px(66.),
            titlebar_session_height: px(74.),
            session_max_width: px(900.),
            sidebar_primary_row_height: px(32.),
            sidebar_footer_height: px(48.),
            sidebar_child_indent: px(12.),
            composer_toolbar_height: px(44.),
            radius_row: px(8.),
            radius_card: px(12.),
            radius_composer: px(24.),
        }
    }
}

#[derive(Clone, Copy)]
pub struct Theme {
    pub colors: Colors,
    pub layout: Layout,
    pub is_dark: bool,
}

impl Theme {
    pub fn light() -> Self {
        Self {
            colors: Colors::light(),
            layout: Layout::default(),
            is_dark: false,
        }
    }

    pub fn dark() -> Self {
        Self {
            colors: Colors::dark(),
            layout: Layout::default(),
            is_dark: true,
        }
    }

    /// 应用默认外观为浅色；配色方案接入偏好前不随窗口外观切换。
    pub fn from_appearance(_appearance: WindowAppearance) -> Self {
        Self::light()
    }

    /// --v2-elevation-floating：与 theme.css 的 4 层阴影逐层一致。
    /// 浅色第 3 层用 0.5px 扩散描边，第 4 层为全透明占位；
    /// 深色第 3 层为白色 0.5px 描边，第 4 层为顶部 -0.5px 高光。
    pub fn menu_shadow(&self) -> Vec<BoxShadow> {
        if self.is_dark {
            vec![
                BoxShadow::new(px(0.), px(8.), rgba(0x0000004d).into()).blur_radius(px(16.)),
                BoxShadow::new(px(0.), px(4.), rgba(0x0000004d).into()).blur_radius(px(8.)),
                BoxShadow::new(px(0.), px(0.), rgba(0xffffff29).into()).spread_radius(px(0.5)),
                BoxShadow::new(px(0.), px(-0.5), rgba(0xffffff0f).into()),
            ]
        } else {
            vec![
                BoxShadow::new(px(0.), px(8.), rgba(0x0000000a).into()).blur_radius(px(16.)),
                BoxShadow::new(px(0.), px(4.), rgba(0x00000014).into()).blur_radius(px(8.)),
                BoxShadow::new(px(0.), px(0.), rgba(0x0000001f).into()).spread_radius(px(0.5)),
                BoxShadow::new(px(0.), px(0.), rgba(0x00000000).into()),
            ]
        }
    }

    /// --v2-replica-shadow-composer：输入卡片的外描边与两层投影。
    pub fn composer_shadow(&self) -> Vec<BoxShadow> {
        if self.is_dark {
            vec![
                BoxShadow::new(px(0.), px(0.), rgba(0xffffff1a).into()).spread_radius(px(0.5)),
                BoxShadow::new(px(0.), px(1.), rgba(0x00000066).into()).blur_radius(px(2.)),
                BoxShadow::new(px(0.), px(10.), rgba(0x0000008c).into())
                    .blur_radius(px(26.))
                    .spread_radius(px(-14.)),
                BoxShadow::new(px(0.), px(0.5), rgba(0xffffff0f).into()).inset(),
            ]
        } else {
            vec![
                BoxShadow::new(px(0.), px(0.), rgba(0x00000017).into()).spread_radius(px(0.5)),
                BoxShadow::new(px(0.), px(1.), rgba(0x0000000d).into()).blur_radius(px(2.)),
                BoxShadow::new(px(0.), px(10.), rgba(0x00000029).into())
                    .blur_radius(px(26.))
                    .spread_radius(px(-14.)),
            ]
        }
    }

    /// --v2-elevation-input：输入框的 3 层阴影，逐层对应 theme.css。
    pub fn input_shadow(&self) -> Vec<BoxShadow> {
        if self.is_dark {
            vec![
                BoxShadow::new(px(0.), px(1.), rgba(0x00000000).into()).blur_radius(px(2.)),
                BoxShadow::new(px(0.), px(0.), rgba(0xffffff29).into()).spread_radius(px(0.5)),
                BoxShadow::new(px(0.), px(-0.5), rgba(0xffffff0f).into()),
            ]
        } else {
            vec![
                BoxShadow::new(px(0.), px(1.), rgba(0x0000001a).into()).blur_radius(px(1.5)),
                BoxShadow::new(px(0.), px(0.), rgba(0x00000024).into()).spread_radius(px(0.5)),
                BoxShadow::new(px(0.), px(0.), rgba(0x00000000).into()),
            ]
        }
    }
}

/// 代码编辑器的字体、状态栏与 diff 行标记配色常量。
///
/// 配色配套内嵌的 VS Code Dark+ 编辑器主题；应用层组件不直接写字面色值。
pub mod editor {
    /// 编辑器与状态栏字体。
    pub const FONT_FAMILY: &str = "Menlo";
    /// 编辑区字号与行高。
    pub const FONT_SIZE: f32 = 13.;
    pub const LINE_HEIGHT: f32 = 21.;
    /// 底部状态栏底色与前景色。
    pub const STATUS_BAR_BG: u32 = 0x007acc;
    pub const STATUS_BAR_FG: u32 = 0xffffff;
    /// diff 行标记、顶部统计与概览标尺三色。
    pub const DIFF_ADDED: u32 = 0x3fb950;
    pub const DIFF_REMOVED: u32 = 0xf85149;
    pub const DIFF_MODIFIED: u32 = 0x58a6ff;
    pub const DIFF_ADDED_BG: u32 = 0x2ea04326;
    pub const DIFF_REMOVED_BG: u32 = 0xf851491f;
    pub const DIFF_MODIFIED_BG: u32 = 0x58a6ff1f;
    pub const DIFF_ADDED_OVERVIEW: u32 = 0x2ea043cc;
    pub const DIFF_REMOVED_OVERVIEW: u32 = 0xf85149cc;
    pub const DIFF_MODIFIED_OVERVIEW: u32 = 0x58a6ffcc;
}
