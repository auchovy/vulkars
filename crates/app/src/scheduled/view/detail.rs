// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 定时任务内联详情：统计四格、最近记录、提示词、执行日志、最近输出与操作。

use gpui::{AnyElement, App, Div, SharedString, Window, div, prelude::*};

use ui::icons::Icon;
use ui::module;
use ui::theme::Theme;

use super::logs::{self, LogsView};
use super::{ScheduledAction, Tone, click};

/// 详情页状态操作：已完成的任务不提供该操作。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatusAction {
    Pause,
    Resume,
}

/// 展开任务卡片时展示的详情数据。
#[derive(Clone, Copy)]
pub struct TaskBodyView<'a> {
    pub next_run: &'a str,
    pub project: &'a str,
    pub run_count: u32,
    pub last_outcome: &'a str,
    pub tone: Tone,
    pub last_fired: &'a str,
    pub fired: bool,
    pub output_preview: Option<&'a str>,
    pub prompt: &'a str,
    pub logs: LogsView<'a>,
    pub last_output: Option<&'a str>,
    pub status_action: Option<StatusAction>,
    /// 有正在进行的暂停/恢复/删除请求时禁用操作按钮。
    pub busy: bool,
    /// 后端接入暂停/恢复/删除接口后才展示操作区。
    pub can_manage: bool,
}

pub(crate) fn render<F>(theme: &Theme, view: &TaskBodyView<'_>, on_action: &F) -> Div
where
    F: Fn(ScheduledAction, &mut Window, &mut App) + Clone + 'static,
{
    let mut body = module::card_body();
    body = body.child(stats(theme, view));
    body = body.child(module::section(
        theme,
        "最近记录",
        recent_record(theme, view).into_any_element(),
    ));
    body = body.child(module::section(
        theme,
        "提示词",
        module::code_block(theme, view.prompt, false).into_any_element(),
    ));
    body = body.child(module::section(
        theme,
        "执行日志",
        logs::render(theme, &view.logs).into_any_element(),
    ));
    if let Some(output) = view.last_output {
        body = body.child(module::section(
            theme,
            "最近输出",
            module::code_block(theme, output, false).into_any_element(),
        ));
    }
    body.child(actions(theme, view, on_action))
}

fn stats(theme: &Theme, view: &TaskBodyView<'_>) -> Div {
    module::stat_row(vec![
        module::stat_cell(theme, "下次运行", view.next_run, false).into_any_element(),
        module::stat_cell(theme, "工作目录", view.project, true).into_any_element(),
        module::stat_cell(theme, "运行次数", view.run_count.to_string(), false).into_any_element(),
        module::stat_cell(theme, "最近结果", view.last_outcome, true).into_any_element(),
    ])
}

fn recent_record(theme: &Theme, view: &TaskBodyView<'_>) -> Div {
    if !view.fired {
        return module::inset_row(theme).child(module::hint(theme, "还没有运行记录。"));
    }
    module::inset_row(theme)
        .child(module::dot(theme, view.tone))
        .child(module::meta_text(theme, view.last_fired))
        .child(module::meta_fill(theme, record_text(view)))
        .child(module::badge_tone(
            theme,
            view.last_outcome,
            Some(view.tone),
        ))
}

fn record_text(view: &TaskBodyView<'_>) -> SharedString {
    if let Some(line) = view.output_preview {
        return SharedString::from(line);
    }
    if view.fired {
        return SharedString::from(view.last_outcome);
    }
    SharedString::from("还没有运行记录。")
}

fn actions<F>(theme: &Theme, view: &TaskBodyView<'_>, on_action: &F) -> Div
where
    F: Fn(ScheduledAction, &mut Window, &mut App) + Clone + 'static,
{
    if !view.can_manage {
        return div();
    }
    let mut buttons: Vec<AnyElement> = Vec::new();
    if let Some(status_action) = view.status_action {
        let (id, label) = match status_action {
            StatusAction::Resume => ("scheduled-resume", "恢复"),
            StatusAction::Pause => ("scheduled-pause", "暂停"),
        };
        buttons.push(
            module::neutral_button(
                theme,
                id,
                label,
                None,
                view.busy,
                click(on_action, ScheduledAction::ToggleTaskStatus),
            )
            .into_any_element(),
        );
    }
    buttons.push(
        module::ghost_button(
            theme,
            "scheduled-delete",
            "删除",
            Some(Icon::OutlineTrash),
            true,
            click(on_action, ScheduledAction::DeleteTask),
        )
        .into_any_element(),
    );
    module::action_row(buttons)
}
