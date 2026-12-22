// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 定时任务屏幕顶层布局：单栏融合页头、空态、分组卡片与新建表单页。

use gpui::{AnyElement, App, ClickEvent, Div, FocusHandle, KeyDownEvent, Window, prelude::*};

use ui::icons::Icon;
use crate::module;
use theme::Theme;

use super::list::{self, TaskEmptyView, TaskGroupView};
use super::new_task::{self, NewTaskView};
use super::{ScheduledAction, click};

/// 主区显示任务列表还是新建任务表单。
pub enum PaneView<'a> {
    List,
    NewTask(&'a NewTaskView<'a>),
}

/// 定时任务屏幕视图数据；所有文本与切片都借用自调用方模型。
pub struct ScheduledView<'a> {
    pub error: Option<&'a str>,
    pub query: &'a str,
    pub search_open: bool,
    pub search_focus: &'a FocusHandle,
    /// 后端支持创建定时任务时才显示新建入口。
    pub can_create: bool,
    /// 列表为空或被搜索过滤空时的空态；为 `None` 时渲染分组。
    pub empty: Option<TaskEmptyView>,
    pub groups: &'a [TaskGroupView<'a>],
    pub pane: PaneView<'a>,
}

/// 渲染整个定时任务屏幕；`on_action` 在点击时收到动作，事件边界只持有
/// 它捕获的轻量实体或小 id。搜索框的按键与聚焦交给调用方。
pub fn render<F, K, C>(
    theme: &Theme,
    view: &ScheduledView<'_>,
    on_action: F,
    on_search_key: K,
    on_search_click: C,
) -> Div
where
    F: Fn(ScheduledAction, &mut Window, &mut App) + Clone + 'static,
    K: Fn(&KeyDownEvent, &mut Window, &mut App) + 'static,
    C: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    if let PaneView::NewTask(form) = &view.pane {
        return crate::shell::page::panel().child(new_task::render(theme, form, &on_action));
    }

    let header = header(theme, view, &on_action, on_search_key, on_search_click);
    let mut children: Vec<AnyElement> = vec![header.into_any_element()];
    if let Some(error) = view.error {
        let banner = if view.can_create {
            module::error_banner(
                theme,
                "scheduled-retry",
                format!("无法加载定时任务 · {error}"),
                "重试",
                click(&on_action, ScheduledAction::Retry),
            )
        } else {
            // 后端未接入时重试没有意义，只展示错误文本，不提供无效按钮。
            module::hint_tone(
                theme,
                format!("无法加载定时任务 · {error}"),
                module::Tone::Danger,
            )
        };
        children.push(banner.into_any_element());
    }
    match view.empty {
        Some(empty) => {
            children.push(empty_state(theme, empty, view.can_create, &on_action).into_any_element())
        }
        None => children.push(list::groups(theme, view.groups, &on_action).into_any_element()),
    }

    crate::shell::page::panel().child(module::page("scheduled-page", false, children))
}

fn header<F, K, C>(
    theme: &Theme,
    view: &ScheduledView<'_>,
    on_action: &F,
    on_search_key: K,
    on_search_click: C,
) -> Div
where
    F: Fn(ScheduledAction, &mut Window, &mut App) + Clone + 'static,
    K: Fn(&KeyDownEvent, &mut Window, &mut App) + 'static,
    C: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    let mut actions = Vec::new();
    if view.search_open {
        actions.push(
            module::search_field(
                theme,
                "scheduled-search",
                view.query,
                "搜索定时任务",
                220.,
                view.search_focus,
                on_search_key,
                on_search_click,
            )
            .into_any_element(),
        );
    } else {
        actions.push(
            module::icon_action(
                theme,
                "scheduled-search-toggle",
                Icon::NewMagnifyingGlass,
                click(on_action, ScheduledAction::ToggleSearch),
            )
            .into_any_element(),
        );
    }
    if view.can_create {
        actions.push(
            module::primary_button(
                theme,
                "scheduled-new",
                "新建定时任务",
                Some(Icon::NewPlus),
                false,
                click(on_action, ScheduledAction::OpenNewTask),
            )
            .into_any_element(),
        );
    }
    module::header(theme, "定时任务", None, None, actions)
}

fn empty_state<F>(theme: &Theme, empty: TaskEmptyView, can_create: bool, on_action: &F) -> Div
where
    F: Fn(ScheduledAction, &mut Window, &mut App) + Clone + 'static,
{
    match empty {
        TaskEmptyView::Loading => module::empty(
            theme,
            Icon::Refresh,
            "正在加载定时任务…",
            "连接服务端后显示全部任务。",
        ),
        TaskEmptyView::Empty => {
            let empty = module::empty(
                theme,
                Icon::Refresh,
                "还没有定时任务",
                if can_create {
                    "新建任务，指定它做什么、什么时候跑、在哪个项目里跑。"
                } else {
                    "当前版本尚未接入定时任务服务，暂时无法新建任务。"
                },
            );
            if can_create {
                empty.child(module::neutral_button(
                    theme,
                    "scheduled-new-empty",
                    "新建定时任务",
                    Some(Icon::NewPlus),
                    false,
                    click(on_action, ScheduledAction::OpenNewTask),
                ))
            } else {
                empty
            }
        }
        TaskEmptyView::NoMatches => module::empty_line(theme, "没有匹配的定时任务"),
    }
}
