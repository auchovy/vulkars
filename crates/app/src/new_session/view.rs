// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 新建会话首页：品牌标识、副标题与项目选择器。
//!
//! 对应 Electron `NewSessionView`：欢迎信息与输入区共用同一中轴，输入区位于
//! 页面垂直中心。组件只读取调用方投影的只读视图，输入区由应用层传入。

use gpui::{AnyElement, App, ClickEvent, Div, IntoElement, Window, div, prelude::*, px};

use ui::icons::{self, Icon};
use theme::{Theme, ui_rem};
use ui::widgets;

/// 选择器触发按钮的只读视图。
pub struct TriggerView<'a> {
    pub label: &'a str,
    pub open: bool,
}

/// 下拉列表中的一行。
pub struct MenuRowView<'a> {
    pub label: &'a str,
    pub selected: bool,
    pub disabled: bool,
}

/// 下拉列表内容。
pub struct MenuView<'a> {
    pub rows: &'a [MenuRowView<'a>],
    pub empty_label: &'a str,
}

/// 新建会话首页的只读视图。
pub struct ScreenView<'a> {
    pub subtitle: &'a str,
    pub project: TriggerView<'a>,
    pub project_menu: Option<MenuView<'a>>,
}

/// 首页交互动作。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScreenAction {
    ToggleProject,
    ChooseProject(usize),
}

/// 渲染新建会话首页；`composer` 为共享输入区元素，垂直居中放置。
pub fn render<F>(
    theme: &Theme,
    view: &ScreenView<'_>,
    composer: impl IntoElement,
    on_action: F,
) -> Div
where
    F: Fn(ScreenAction, &mut Window, &mut App) + Clone + 'static,
{
    let project_trigger = selector(
        theme,
        "new-session-project",
        &view.project,
        view.project_menu.as_ref(),
        ScreenAction::ToggleProject,
        ScreenAction::ChooseProject,
        &on_action,
    );

    let welcome = div()
        .mb(px(12.))
        .flex()
        .items_center()
        .justify_center()
        .child(icons::brand_wordmark(36., theme.colors.brand_logo));

    let subtitle = div()
        .mb(px(24.))
        .w_full()
        .text_center()
        .text_size(ui_rem(14.))
        .line_height(ui_rem(22.))
        .text_color(theme.colors.text_secondary)
        .child(view.subtitle.to_owned());

    let context = div()
        .mb(px(8.))
        .w_full()
        .flex()
        .flex_col()
        .items_start()
        .gap(px(4.))
        .child(project_trigger);

    crate::shell::page::panel()
        .px(px(24.))
        .child(
            div()
                .flex_1()
                .min_h(px(0.))
                .w_full()
                .flex()
                .flex_col()
                .justify_end()
                .items_center()
                .child(
                    div()
                        .w_full()
                        .max_w(theme.layout.session_max_width)
                        .flex()
                        .flex_col()
                        .child(welcome)
                        .child(subtitle)
                        .child(context),
                ),
        )
        .child(div().w_full().flex().flex_col().child(composer))
        .child(div().flex_1().min_h(px(0.)))
}

fn selector<F>(
    theme: &Theme,
    id: &'static str,
    view: &TriggerView<'_>,
    menu: Option<&MenuView<'_>>,
    toggle: ScreenAction,
    choose: fn(usize) -> ScreenAction,
    on_action: &F,
) -> AnyElement
where
    F: Fn(ScreenAction, &mut Window, &mut App) + Clone + 'static,
{
    let trigger = div()
        .id(id)
        .h(px(30.))
        .pl(px(10.))
        .pr(px(8.))
        .flex()
        .items_center()
        .gap(px(6.))
        .rounded(px(999.))
        .text_size(ui_rem(13.))
        .line_height(ui_rem(20.))
        .text_color(theme.colors.text_tertiary)
        .when(view.open, |el| el.bg(theme.colors.active_bg))
        .when(!view.open, |el| {
            el.hover(|style| {
                style
                    .bg(theme.colors.hover_bg)
                    .text_color(theme.colors.text_base)
            })
        })
        .on_click(click(on_action, toggle))
        .child(Icon::Folder.view(16., theme.colors.text_muted))
        .child(view.label.to_owned());

    let panel = menu.map(|menu| {
        let rows: Vec<AnyElement> = menu
            .rows
            .iter()
            .enumerate()
            .map(|(index, row)| {
                widgets::list_row(
                    theme,
                    format!("{id}-row-{index}"),
                    row.label,
                    row.selected,
                    row.disabled,
                    click(on_action, choose(index)),
                )
                .into_any_element()
            })
            .collect();
        div()
            .id(format!("{id}-panel"))
            .absolute()
            .top(px(38.))
            .left(px(0.))
            .child(
                widgets::popover(theme, format!("{id}-popover"))
                    .min_w(px(220.))
                    .when(rows.is_empty(), |el| {
                        el.child(
                            div()
                                .px(px(8.))
                                .py(px(8.))
                                .text_size(ui_rem(13.))
                                .line_height(ui_rem(20.))
                                .text_color(theme.colors.text_muted)
                                .child(menu.empty_label.to_owned()),
                        )
                    })
                    .children(rows),
            )
    });

    div()
        .relative()
        .flex_shrink_0()
        .child(trigger)
        .children(panel)
        .into_any_element()
}

fn click<F>(
    on_action: &F,
    action: ScreenAction,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static
where
    F: Fn(ScreenAction, &mut Window, &mut App) + Clone + 'static,
{
    let handler = on_action.clone();
    move |_, window, cx| handler(action, window, cx)
}
