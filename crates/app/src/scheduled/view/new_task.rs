// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 新建定时任务表单页：返回链接、步骤、字段、频率选择、项目与权限选择及底部操作。

use gpui::{AnyElement, App, Div, Stateful, Window, prelude::*};

use crate::module;
use theme::Theme;
use ui::widgets;

use super::{ScheduledAction, Tone, click};

/// 新建表单的两步。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormStep {
    Task,
    Place,
}

/// 频率选择项。
pub struct FrequencyView<'a> {
    pub label: &'a str,
    pub selected: bool,
}

/// 项目选项。
pub struct ProjectView<'a> {
    pub name: &'a str,
    pub directory: &'a str,
    pub active: bool,
}

/// 权限范围选项。
pub struct PermissionView<'a> {
    pub label: &'a str,
    pub description: &'a str,
    pub active: bool,
}

/// 新建任务表单视图数据。
pub struct NewTaskView<'a> {
    pub step: FormStep,
    pub name: &'a str,
    pub prompt: &'a str,
    pub frequencies: &'a [FrequencyView<'a>],
    pub cron: Option<&'a str>,
    pub cron_valid: bool,
    pub directory: &'a str,
    pub projects: &'a [ProjectView<'a>],
    pub permissions: &'a [PermissionView<'a>],
    pub submitting: bool,
    pub can_next: bool,
    pub can_submit: bool,
}

pub fn render<F>(theme: &Theme, view: &NewTaskView<'_>, on_action: &F) -> Stateful<Div>
where
    F: Fn(ScheduledAction, &mut Window, &mut App) + Clone + 'static,
{
    let back = module::back(
        theme,
        "scheduled-new-back-link",
        "定时任务",
        click(on_action, ScheduledAction::CancelNewTask),
    );
    let header = module::header(
        theme,
        "新建定时任务",
        None,
        Some("设置任务做什么、什么时候跑、在哪个项目里跑。"),
        Vec::new(),
    );

    let mut fields: Vec<AnyElement> = vec![
        module::inline(vec![
            widgets::step_chip(theme, 1, "任务", view.step == FormStep::Task).into_any_element(),
            widgets::step_chip(theme, 2, "项目与权限", view.step == FormStep::Place)
                .into_any_element(),
        ])
        .into_any_element(),
    ];
    match view.step {
        FormStep::Task => task_fields(theme, view, on_action, &mut fields),
        FormStep::Place => place_fields(theme, view, on_action, &mut fields),
    }

    let note = if view.submitting {
        "正在根据提示词确定执行时间…"
    } else {
        "新任务会先暂停，确认无误后在「定时任务」里启用。"
    };
    let card = module::card(theme, false)
        .child(module::form_body(fields))
        .child(module::form_footer(
            theme,
            note,
            action_buttons(theme, view, on_action).into_any_element(),
        ));

    module::page(
        "scheduled-new-page",
        false,
        vec![
            back.into_any_element(),
            header.into_any_element(),
            card.into_any_element(),
        ],
    )
}

fn action_buttons<F>(theme: &Theme, view: &NewTaskView<'_>, on_action: &F) -> Div
where
    F: Fn(ScheduledAction, &mut Window, &mut App) + Clone + 'static,
{
    let mut buttons: Vec<AnyElement> = vec![
        module::neutral_button(
            theme,
            "scheduled-new-cancel",
            "取消",
            None,
            false,
            click(on_action, ScheduledAction::CancelNewTask),
        )
        .into_any_element(),
    ];
    match view.step {
        FormStep::Task => buttons.push(
            module::primary_button(
                theme,
                "scheduled-new-next",
                "下一步",
                None,
                !view.can_next,
                click(on_action, ScheduledAction::NextStep),
            )
            .into_any_element(),
        ),
        FormStep::Place => {
            buttons.push(
                module::neutral_button(
                    theme,
                    "scheduled-new-back",
                    "上一步",
                    None,
                    false,
                    click(on_action, ScheduledAction::BackStep),
                )
                .into_any_element(),
            );
            buttons.push(
                module::primary_button(
                    theme,
                    "scheduled-new-submit",
                    "创建",
                    None,
                    !view.can_submit,
                    click(on_action, ScheduledAction::SubmitNewTask),
                )
                .into_any_element(),
            );
        }
    }
    module::action_row(buttons)
}

fn task_fields<F>(
    theme: &Theme,
    view: &NewTaskView<'_>,
    on_action: &F,
    fields: &mut Vec<AnyElement>,
) where
    F: Fn(ScheduledAction, &mut Window, &mut App) + Clone + 'static,
{
    fields.push(
        module::form_field(vec![
            widgets::field_label(theme, "名称").into_any_element(),
            widgets::input_box(
                theme,
                if view.name.is_empty() {
                    "未命名定时任务"
                } else {
                    view.name
                },
            )
            .w_full()
            .into_any_element(),
            module::hint(theme, "显示在任务列表中，默认取提示词第一行。").into_any_element(),
        ])
        .into_any_element(),
    );

    let prompt = if view.prompt.is_empty() {
        "总结昨天的提交和待办事项。"
    } else {
        view.prompt
    };
    fields.push(
        module::form_field(vec![
            widgets::field_label(theme, "你想让我定期做什么？").into_any_element(),
            module::text_area(theme, prompt, view.prompt.is_empty()).into_any_element(),
        ])
        .into_any_element(),
    );

    fields.push(
        module::form_field(vec![
            widgets::field_label(theme, "执行计划").into_any_element(),
            frequency_group(theme, view.frequencies, on_action),
        ])
        .into_any_element(),
    );

    if let Some(cron) = view.cron {
        let hint = if view.cron_valid {
            module::hint(theme, "五个字段：分、时、日、月、星期。")
        } else {
            module::hint_tone(
                theme,
                "请输入有效的五字段 Cron 表达式，例如 0 9 * * 1-5。",
                Tone::Danger,
            )
        };
        fields.push(
            module::form_field(vec![
                widgets::field_label(theme, "Cron 表达式").into_any_element(),
                widgets::input_box(theme, cron).w_full().into_any_element(),
                hint.into_any_element(),
            ])
            .into_any_element(),
        );
    }

    fields.push(
        module::hint(theme, "选择重复频率，具体时间在保存时从提示词中解析。").into_any_element(),
    );
}

fn place_fields<F>(
    theme: &Theme,
    view: &NewTaskView<'_>,
    on_action: &F,
    fields: &mut Vec<AnyElement>,
) where
    F: Fn(ScheduledAction, &mut Window, &mut App) + Clone + 'static,
{
    let mut project_choices: Vec<AnyElement> = vec![
        widgets::field_label(theme, "项目").into_any_element(),
        widgets::input_box(theme, view.directory)
            .w_full()
            .into_any_element(),
    ];
    for (index, project) in view.projects.iter().enumerate() {
        project_choices.push(
            widgets::option_row(
                theme,
                format!("scheduled-project-{index}"),
                project.name,
                project.directory,
                project.active,
                click(on_action, ScheduledAction::ChooseProject(index)),
            )
            .into_any_element(),
        );
    }
    project_choices
        .push(module::hint(theme, "任务将在此项目的工作目录中运行。").into_any_element());
    fields.push(module::form_field(project_choices).into_any_element());

    let mut permission_choices: Vec<AnyElement> =
        vec![widgets::field_label(theme, "权限范围").into_any_element()];
    for (index, permission) in view.permissions.iter().enumerate() {
        permission_choices.push(
            widgets::option_card(
                theme,
                format!("scheduled-permission-{}", permission.label),
                permission.label,
                permission.description,
                permission.active,
                click(on_action, ScheduledAction::ChoosePermission(index)),
            )
            .into_any_element(),
        );
    }
    fields.push(module::form_field(permission_choices).into_any_element());
}

fn frequency_group<F>(theme: &Theme, frequencies: &[FrequencyView<'_>], on_action: &F) -> AnyElement
where
    F: Fn(ScheduledAction, &mut Window, &mut App) + Clone + 'static,
{
    let chips: Vec<AnyElement> = frequencies
        .iter()
        .enumerate()
        .map(|(index, kind)| {
            widgets::chip(
                theme,
                format!("scheduled-frequency-{}", kind.label),
                kind.label,
                kind.selected,
                click(on_action, ScheduledAction::ChooseFrequency(index)),
            )
            .into_any_element()
        })
        .collect();
    widgets::chip_group(theme, chips).into_any_element()
}
