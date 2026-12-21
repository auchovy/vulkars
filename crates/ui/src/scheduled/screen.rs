// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 定时任务屏幕顶层布局：标题栏与左右分栏，以及跨子区域的点击动作。

use gpui::{
    App, ClickEvent, Div, FontWeight, Window, div, prelude::*, px,
};

use crate::theme::Theme;
use crate::widgets;

use super::detail::{self, DetailView};
use super::list::{self, ListView};
use super::new_task::{self, NewTaskView};

/// 定时任务屏幕的点击动作；索引指向传入视图的对应切片或固定选项顺序。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScheduledAction {
    Retry,
    OpenNewTask,
    SelectFilter(usize),
    SelectTask(usize),
    ToggleTaskStatus,
    DeleteTask,
    CancelNewTask,
    NextStep,
    BackStep,
    SubmitNewTask,
    ChooseFrequency(usize),
    ChooseProject(usize),
    ChoosePermission(usize),
}

/// 右侧区域显示任务详情还是新建任务表单。
pub enum PaneView<'a> {
    Detail(Option<&'a DetailView<'a>>),
    NewTask(&'a NewTaskView<'a>),
}

/// 定时任务屏幕视图数据；所有文本与切片都借用自调用方模型。
pub struct ScheduledView<'a> {
    pub error: Option<&'a str>,
    /// 新建表单打开时隐藏标题栏的新建按钮。
    pub show_new_button: bool,
    pub list: ListView<'a>,
    pub pane: PaneView<'a>,
}

/// 渲染整个定时任务屏幕；`on_action` 在点击时收到动作，事件边界只持有
/// 它捕获的轻量实体或小 id。
pub fn render<F>(theme: &Theme, view: &ScheduledView<'_>, on_action: F) -> Div
where
    F: Fn(ScheduledAction, &mut Window, &mut App) + Clone + 'static,
{
    let mut header = div()
        .flex_shrink_0()
        .h(theme.layout.titlebar_height)
        .px_5()
        .flex()
        .items_center()
        .gap_3()
        .border_b_1()
        .border_color(theme.colors.hairline)
        .bg(theme.colors.titlebar_bg)
        .child(
            div()
                .text_size(px(15.))
                .font_weight(FontWeight::SEMIBOLD)
                .child("定时任务"),
        );

    if let Some(error) = view.error {
        header = header.child(
            div()
                .flex_1()
                .min_w(px(0.))
                .truncate()
                .text_size(px(12.))
                .text_color(theme.colors.accent)
                .child(format!("无法加载定时任务 · {error}")),
        );
        header = header.child(widgets::compact_button(
            theme,
            "scheduled-retry",
            "重试",
            false,
            click(&on_action, ScheduledAction::Retry),
        ));
    } else {
        header = header.child(div().flex_1());
    }

    if view.show_new_button {
        header = header.child(widgets::compact_button(
            theme,
            "scheduled-new",
            "新建定时任务",
            true,
            click(&on_action, ScheduledAction::OpenNewTask),
        ));
    }

    let list = list::render(theme, &view.list, &on_action);
    let pane = match &view.pane {
        PaneView::Detail(detail_view) => detail::render(theme, *detail_view, &on_action),
        PaneView::NewTask(form) => new_task::render(theme, form, &on_action),
    };

    div()
        .size_full()
        .flex()
        .flex_col()
        .bg(theme.colors.main_bg)
        .text_color(theme.colors.text_base)
        .child(header)
        .child(
            div()
                .flex_1()
                .min_h(px(0.))
                .flex()
                .flex_row()
                .child(list)
                .child(pane),
        )
}

pub(super) fn click<F>(
    on_action: &F,
    action: ScheduledAction,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static
where
    F: Fn(ScheduledAction, &mut Window, &mut App) + Clone + 'static,
{
    let handler = on_action.clone();
    move |_, window, cx| handler(action, window, cx)
}
