// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use gpui::{Pixels, px};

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
    /// 大弹窗圆角，用于接近铺满窗口的设置弹窗
    pub radius_dialog: Pixels,
}

impl Layout {
    /// 会话标题栏相对基础条向下溢出的高度；非 Windows 主内容顶部需要预留
    /// 这段高度，避免下溢的标题行与视图标签行被内容覆盖。
    pub fn session_titlebar_overhang(&self) -> Pixels {
        self.titlebar_session_height - self.titlebar_base_height
    }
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
            radius_dialog: px(16.),
        }
    }
}
