// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 收件箱左侧列表：筛选行、搜索框、分组头、空态与滚动容器。

use gpui::{
    AnyElement, App, Div, FontWeight, SharedString, Stateful, Window, div, prelude::*, px,
};

use crate::theme::Theme;
use crate::widgets;

use super::item::{self, InboxItemView};
use super::{InboxAction, InboxView, click};

/// 列表空态的三种文案。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InboxEmptyView {
    /// 正在加载且尚无事项。
    Loading,
    /// 加载完成但没有事项。
    NoItems,
    /// 有事项但没有匹配筛选或搜索词。
    NoMatches,
}

impl InboxEmptyView {
    pub(crate) fn copy(self) -> (&'static str, &'static str) {
        match self {
            Self::Loading => (
                "正在加载收件箱…",
                "连接服务端后显示待处理事项。",
            ),
            Self::NoItems => (
                "暂时没有需要处理的事项",
                "定时任务的产出、失败和权限请求会出现在这里。",
            ),
            Self::NoMatches => ("没有匹配的事项", "换个筛选或搜索词，查看其他事项。"),
        }
    }
}

/// 筛选行中的一个筛选项。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InboxFilterView<'a> {
    pub label: &'a str,
    pub selected: bool,
}

/// 分组头数据。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InboxGroupHeaderView<'a> {
    pub title: &'a str,
    pub count: usize,
    /// 可折叠分组点击后触发 [`InboxAction::ToggleDone`]。
    pub collapsible: bool,
}

/// 一组列表内容：可选分组头加事项行。
pub struct InboxGroupView<'a> {
    pub header: Option<InboxGroupHeaderView<'a>>,
    pub items: &'a [InboxItemView<'a>],
}

/// 列表区域视图数据；`empty` 非空时展示空态替代滚动列表。
pub struct InboxListView<'a> {
    pub groups: &'a [InboxGroupView<'a>],
    pub empty: Option<InboxEmptyView>,
}

pub(crate) fn render<F>(
    theme: &Theme,
    view: &InboxView<'_>,
    on_action: &F,
) -> Div
where
    F: Fn(InboxAction, &mut Window, &mut App) + Clone + 'static,
{
    let mut list = div()
        .w(px(380.))
        .flex_shrink_0()
        .h_full()
        .min_h(px(0.))
        .flex()
        .flex_col()
        .border_r_1()
        .border_color(theme.colors.hairline);

    list = list.child(
        div()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap_2()
            .p_4()
            .border_b_1()
            .border_color(theme.colors.hairline)
            .child(filter_row(theme, view.filters, on_action))
            .child(search_box(theme, view.query)),
    );

    if let Some(empty) = view.list.empty {
        let (title, hint) = empty.copy();
        let mut list = list.child(
            div()
                .p_6()
                .child(widgets::empty_state_with_icon(theme, "✉", title, hint)),
        );
        if empty == InboxEmptyView::NoItems {
            list = list.child(div().px_6().child(widgets::compact_button(
                theme,
                "inbox-empty-scheduled",
                "打开定时任务",
                true,
                click(on_action, InboxAction::OpenScheduled),
            )));
        }
        return list;
    }

    list.child(
        div()
            .id("inbox-list-scroll")
            .flex_1()
            .min_h(px(0.))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_1()
            .p_3()
            .children(list_rows(theme, view, on_action)),
    )
}

fn list_rows<F>(
    theme: &Theme,
    view: &InboxView<'_>,
    on_action: &F,
) -> Vec<AnyElement>
where
    F: Fn(InboxAction, &mut Window, &mut App) + Clone + 'static,
{
    let mut rows = Vec::new();
    let mut item_index = 0usize;
    for group in view.list.groups {
        if let Some(header) = &group.header {
            rows.push(group_header(theme, header, on_action).into_any_element());
        }
        for item in group.items {
            rows.push(
                item::render(theme, item, item_index, view.now, on_action)
                    .into_any_element(),
            );
            item_index += 1;
        }
    }
    rows
}

fn filter_row<F>(
    theme: &Theme,
    filters: &[InboxFilterView<'_>],
    on_action: &F,
) -> Div
where
    F: Fn(InboxAction, &mut Window, &mut App) + Clone + 'static,
{
    div().flex().items_center().gap_1().children(
        filters.iter().enumerate().map(|(index, filter)| {
            let colors = theme.colors;
            div()
                .id(format!("inbox-filter-{}", filter.label))
                .h(px(24.))
                .px_2()
                .flex()
                .items_center()
                .rounded_md()
                .text_size(px(12.))
                .cursor_pointer()
                .when(filter.selected, |el| {
                    el.bg(colors.active_bg).text_color(colors.text_base)
                })
                .when(!filter.selected, |el| {
                    el.text_color(colors.text_secondary)
                        .hover(|style| style.bg(colors.hover_bg))
                })
                .on_click(click(on_action, InboxAction::SelectFilter(index)))
                .child(SharedString::from(filter.label))
        }),
    )
}

fn search_box(theme: &Theme, query: &str) -> Div {
    let text = if query.is_empty() {
        "搜索收件箱".to_string()
    } else {
        format!("搜索：{}", query)
    };
    div()
        .flex()
        .items_center()
        .gap_2()
        .h(px(30.))
        .px_3()
        .rounded_md()
        .bg(theme.colors.raised_bg)
        .border_1()
        .border_color(theme.colors.hairline)
        .text_size(px(12.))
        .text_color(theme.colors.text_muted)
        .child(text)
}

fn group_header<F>(
    theme: &Theme,
    header: &InboxGroupHeaderView<'_>,
    on_action: &F,
) -> Stateful<Div>
where
    F: Fn(InboxAction, &mut Window, &mut App) + Clone + 'static,
{
    let element = div()
        .id(format!("inbox-group-{}", header.title))
        .flex()
        .items_center()
        .gap_2()
        .px_2()
        .pt_2()
        .pb_1()
        .child(
            div()
                .text_size(px(12.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.colors.text_secondary)
                .child(SharedString::from(header.title)),
        )
        .child(
            div()
                .text_size(px(11.))
                .text_color(theme.colors.text_muted)
                .child(format!("{}", header.count)),
        );
    if header.collapsible {
        element
            .cursor_pointer()
            .on_click(click(on_action, InboxAction::ToggleDone))
    } else {
        element
    }
}
