// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 探索页视觉组件：页头（tab 与搜索框）、市场分组与条目卡片、
//! 插件/技能详情面板。
//!
//! 组件只接收借用视图与回调；探索状态、目录数据与路由同步由 app 层负责。

pub mod detail;
pub mod header;
pub mod market;

use gpui::{App, ClickEvent, Div, KeyDownEvent, Window, div, prelude::*, px};

use crate::theme::Theme;

pub use detail::{
    CatalogPluginDetailView, CatalogSkillDetailView, DetailContentView, DetailView,
    PluginDetailView, SkillDetailView,
};
pub use header::{HeaderView, TabView};
pub use market::{EntryView, GroupView, MarketView, SectionView};

/// 探索页界面动作；索引由调用方在投影视图时按顺序提供。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExploreAction {
    /// 切换到第 `usize` 个页头 tab。
    OpenTab(usize),
    /// 选中市场条目，`usize` 为条目在所有分组中的扁平下标。
    SelectEntry(usize),
}

/// 探索页整体视图；所有文本借用自调用方投影。
pub struct ExploreView<'a> {
    pub header: HeaderView<'a>,
    pub market: MarketView<'a>,
    pub detail: Option<DetailView<'a>>,
}

/// 渲染探索页：页头、左侧市场列表与右侧详情面板。
pub fn render<F, K, C>(
    theme: &Theme,
    view: &ExploreView<'_>,
    on_action: F,
    on_search_key: K,
    on_search_click: C,
) -> Div
where
    F: Fn(ExploreAction, &mut Window, &mut App) + Clone + 'static,
    K: Fn(&KeyDownEvent, &mut Window, &mut App) + 'static,
    C: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    div()
        .size_full()
        .flex()
        .flex_col()
        .bg(theme.colors.main_bg)
        .text_color(theme.colors.text_base)
        .child(header::render(
            theme,
            &view.header,
            on_action.clone(),
            on_search_key,
            on_search_click,
        ))
        .child(
            div()
                .flex_1()
                .min_h(px(0.))
                .flex()
                .flex_row()
                .child(market::render(theme, &view.market, on_action))
                .child(detail::render(theme, view.detail.as_ref())),
        )
}

/// 条目色调桶映射到主题颜色。
pub(super) fn tone_color(theme: &Theme, tone: usize) -> gpui::Rgba {
    match tone % 8 {
        0 => theme.colors.accent,
        1 => theme.colors.success,
        2 => theme.colors.avatar_bg,
        3 => theme.colors.text_secondary,
        4 => theme.colors.text_weak,
        5 => theme.colors.accent,
        6 => theme.colors.success,
        _ => theme.colors.avatar_bg,
    }
}

/// 没有自带图标的条目用名称首字符作占位。
pub(super) fn first_char(value: &str) -> String {
    value
        .chars()
        .next()
        .map(|ch| ch.to_string())
        .unwrap_or_else(|| "?".to_string())
}
