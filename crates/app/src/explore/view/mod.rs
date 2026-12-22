// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 探索页融合布局：宽页市场列表（页头、分段控件、分组与分类条目行）
//! 与条目详情页。对应 Electron `packages/app/src/explore/{route,market}.tsx`
//! 与 `explore.css`。
//!
//! 只负责布局组合，使用 `crate::module` 的通用融合页组件；状态、路由与目录
//! 数据由 [`super::screen`] 负责。

mod detail;
mod header;
mod market;

use gpui::prelude::*;
use gpui::{App, ClickEvent, Div, FocusHandle, KeyDownEvent, Stateful, Window};

use crate::module;
use theme::Theme;
use ui::widgets::SegmentedDrag;

use super::catalog::{ExploreSection, MarketEntry, MarketGroup};

/// 探索页交互动作；条目索引按市场列表的分组、分类、条目顺序扁平计数。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ExploreAction {
    /// 切换到第若干分段（0 插件、1 技能）。
    OpenTab(usize),
    /// 分段控件的拖动状态更新。
    DragTab(SegmentedDrag),
    /// 放弃分段控件的本次拖动。
    CancelTabDrag,
    /// 打开一条市场条目的详情页。
    SelectEntry(usize),
    /// 从详情页返回市场列表。
    Back,
}

/// 探索页屏幕视图数据；文本与分组切片借用自调用方。
pub struct ExploreView<'a> {
    pub section: ExploreSection,
    pub query: &'a str,
    pub search_focus: &'a FocusHandle,
    pub groups: &'a [MarketGroup],
    pub selected: Option<&'a MarketEntry>,
    pub segmented_drag: Option<SegmentedDrag>,
}

/// 渲染探索页：有选中条目时展示详情页，否则展示宽页市场列表。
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
    let page = match view.selected {
        Some(entry) => detail::render(theme, entry, &on_action),
        None => list_page(theme, view, &on_action, on_search_key, on_search_click),
    };
    crate::shell::page::panel().child(page)
}

fn list_page<F, K, C>(
    theme: &Theme,
    view: &ExploreView<'_>,
    on_action: &F,
    on_search_key: K,
    on_search_click: C,
) -> Stateful<Div>
where
    F: Fn(ExploreAction, &mut Window, &mut App) + Clone + 'static,
    K: Fn(&KeyDownEvent, &mut Window, &mut App) + 'static,
    C: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    let top = header::render(theme, view, on_action, on_search_key, on_search_click);
    let groups = market::render(theme, view, on_action);

    module::page(
        "explore-page",
        true,
        vec![top.into_any_element(), groups.into_any_element()],
    )
}

pub(crate) fn click<F>(
    on_action: &F,
    action: ExploreAction,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static
where
    F: Fn(ExploreAction, &mut Window, &mut App) + Clone + 'static,
{
    let handler = on_action.clone();
    move |_, window, cx| {
        cx.stop_propagation();
        handler(action, window, cx);
    }
}
