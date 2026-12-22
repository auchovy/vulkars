// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 定时任务分组与卡片：分组标题、任务卡片与展开后的内联详情。

use gpui::{AnyElement, App, Div, Window, prelude::*};

use ui::icons::Icon;
use ui::module;
use ui::theme::Theme;

use super::detail::{self, TaskBodyView};
use super::{ScheduledAction, Tone, click};

/// 列表主体的空态种类。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskEmptyView {
    /// 首次加载且还没有任何任务。
    Loading,
    /// 任务列表为空，引导新建任务。
    Empty,
    /// 有任务但被搜索词过滤空。
    NoMatches,
}

/// 一组任务卡片：分组标题与可见卡片。
pub struct TaskGroupView<'a> {
    pub title: &'a str,
    pub count: usize,
    pub tasks: &'a [TaskRowView<'a>],
}

/// 任务卡片与展开详情的只读数据。
#[derive(Clone, Copy)]
pub struct TaskRowView<'a> {
    pub id: &'a str,
    pub display_name: &'a str,
    pub when: &'a str,
    pub status_label: &'a str,
    pub tone: Tone,
    pub failed: bool,
    pub next_due: Option<&'a str>,
    pub expanded: bool,
    pub body: TaskBodyView<'a>,
}

/// 渲染全部非空分组；卡片索引按分组顺序扁平累加。
pub(crate) fn groups<F>(theme: &Theme, groups: &[TaskGroupView<'_>], on_action: &F) -> Div
where
    F: Fn(ScheduledAction, &mut Window, &mut App) + Clone + 'static,
{
    let mut index = 0usize;
    let mut sections: Vec<AnyElement> = Vec::new();
    for group in groups {
        let cards: Vec<AnyElement> = group
            .tasks
            .iter()
            .map(|task| {
                let card = task_card(theme, task, index, on_action);
                index += 1;
                card.into_any_element()
            })
            .collect();
        let title = module::group_header(
            theme,
            format!("scheduled-group-{}", group.title),
            group.title,
            Some(group.count),
            None,
            None,
        );
        sections.push(
            module::group(vec![
                title.into_any_element(),
                module::card_stack(cards).into_any_element(),
            ])
            .into_any_element(),
        );
    }
    module::group_stack(sections)
}

fn task_card<F>(theme: &Theme, task: &TaskRowView<'_>, index: usize, on_action: &F) -> Div
where
    F: Fn(ScheduledAction, &mut Window, &mut App) + Clone + 'static,
{
    let open = task.expanded;
    let glyph = module::glyph(theme, Icon::Refresh, Some(task.tone));

    let mut meta: Vec<AnyElement> = vec![
        module::meta_text(theme, task.when).into_any_element(),
        module::meta_sep(theme).into_any_element(),
        module::meta_text(theme, task.status_label).into_any_element(),
    ];
    if task.failed {
        meta.push(module::meta_sep(theme).into_any_element());
        meta.push(module::meta_tone(theme, "失败", Tone::Danger).into_any_element());
    }
    if let Some(due) = task.next_due {
        meta.push(module::meta_sep(theme).into_any_element());
        meta.push(module::meta_text(theme, due).into_any_element());
    }

    let head = module::card_head(
        theme,
        Some(glyph),
        task.display_name,
        meta,
        Some(module::trail(theme, open)),
    );

    module::card(theme, open)
        .child(module::card_trigger(
            theme,
            format!("scheduled-task-{}", task.id),
            click(on_action, ScheduledAction::SelectTask(index)),
            head.into_any_element(),
        ))
        .when(open, |el| {
            el.child(detail::render(theme, &task.body, on_action))
        })
}
