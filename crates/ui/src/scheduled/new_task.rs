// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 新建定时任务表单：步骤、字段、频率选择、项目与权限选择及底部操作。

use gpui::{
    App, Div, FontWeight, SharedString, Stateful, Window, div, prelude::*, px,
};

use crate::theme::Theme;
use crate::widgets;

use super::screen::{ScheduledAction, click};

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

pub fn render<F>(theme: &Theme, view: &NewTaskView<'_>, on_action: &F) -> Div
where
    F: Fn(ScheduledAction, &mut Window, &mut App) + Clone + 'static,
{
    let mut body = div()
        .id("scheduled-new-scroll")
        .flex_1()
        .min_h(px(0.))
        .overflow_y_scroll()
        .p_6()
        .flex()
        .flex_col()
        .gap_4();

    body = body.child(
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .text_size(px(18.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("新建定时任务"),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(theme.colors.text_muted)
                    .child("设置任务做什么、什么时候跑、在哪个项目里跑。"),
            ),
    );

    body = body.child(
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(widgets::step_chip(
                theme,
                1,
                "任务",
                view.step == FormStep::Task,
            ))
            .child(widgets::step_chip(
                theme,
                2,
                "项目与权限",
                view.step == FormStep::Place,
            )),
    );

    body = match view.step {
        FormStep::Task => task_fields(theme, view, on_action, body),
        FormStep::Place => place_fields(theme, view, on_action, body),
    };

    let mut footer = div()
        .flex_shrink_0()
        .flex()
        .flex_col()
        .gap_2()
        .px_6()
        .py_4()
        .border_t_1()
        .border_color(theme.colors.hairline);
    footer = footer.child(
        div()
            .text_size(px(11.))
            .text_color(theme.colors.text_muted)
            .child(if view.submitting {
                "正在根据提示词确定执行时间…"
            } else {
                "新任务会先暂停，确认无误后在「定时任务」里启用。"
            }),
    );

    let mut buttons = div().flex().items_center().gap_2().child(widgets::compact_button(
        theme,
        "scheduled-new-cancel",
        "取消",
        false,
        click(on_action, ScheduledAction::CancelNewTask),
    ));
    match view.step {
        FormStep::Task => {
            buttons = buttons.child(widgets::compact_button(
                theme,
                "scheduled-new-next",
                "下一步",
                view.can_next,
                click(on_action, ScheduledAction::NextStep),
            ));
        }
        FormStep::Place => {
            buttons = buttons
                .child(widgets::compact_button(
                    theme,
                    "scheduled-new-back",
                    "上一步",
                    false,
                    click(on_action, ScheduledAction::BackStep),
                ))
                .child(widgets::compact_button(
                    theme,
                    "scheduled-new-submit",
                    "创建",
                    view.can_submit,
                    click(on_action, ScheduledAction::SubmitNewTask),
                ));
        }
    }
    footer = footer.child(buttons);

    div()
        .flex_1()
        .min_w(px(0.))
        .min_h(px(0.))
        .h_full()
        .flex()
        .flex_col()
        .child(body)
        .child(footer)
}

fn task_fields<F>(
    theme: &Theme,
    view: &NewTaskView<'_>,
    on_action: &F,
    mut body: Stateful<Div>,
) -> Stateful<Div>
where
    F: Fn(ScheduledAction, &mut Window, &mut App) + Clone + 'static,
{
    body = body.child(
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(widgets::field_label(theme, "名称"))
            .child(widgets::input_box(
                theme,
                if view.name.is_empty() {
                    "未命名定时任务"
                } else {
                    view.name
                },
            ))
            .child(
                div()
                    .text_size(px(11.))
                    .text_color(theme.colors.text_muted)
                    .child("显示在任务列表中，默认取提示词第一行。"),
            ),
    );

    body = body.child(
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(widgets::field_label(theme, "你想让我定期做什么？"))
            .child(
                div()
                    .p_3()
                    .min_h(px(88.))
                    .rounded_md()
                    .bg(theme.colors.raised_bg)
                    .border_1()
                    .border_color(theme.colors.hairline)
                    .text_size(px(13.))
                    .line_height(px(22.))
                    .text_color(if view.prompt.is_empty() {
                        theme.colors.text_muted
                    } else {
                        theme.colors.text_base
                    })
                    .child(SharedString::from(if view.prompt.is_empty() {
                        "总结昨天的提交和待办事项。"
                    } else {
                        view.prompt
                    })),
            ),
    );

    body = body.child(
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(widgets::field_label(theme, "执行计划"))
            .child(frequency_row(theme, view.frequencies, on_action)),
    );

    if let Some(cron) = view.cron {
        let valid = view.cron_valid;
        body = body.child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(widgets::field_label(theme, "Cron 表达式"))
                .child(widgets::input_box(theme, cron))
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(if valid {
                            theme.colors.text_muted
                        } else {
                            theme.colors.accent
                        })
                        .child(if valid {
                            "五个字段：分、时、日、月、星期。"
                        } else {
                            "请输入有效的五字段 Cron 表达式，例如 0 9 * * 1-5。"
                        }),
                ),
        );
    }

    body.child(
        div()
            .text_size(px(11.))
            .text_color(theme.colors.text_muted)
            .child("选择重复频率，具体时间在保存时从提示词中解析。"),
    )
}

fn place_fields<F>(
    theme: &Theme,
    view: &NewTaskView<'_>,
    on_action: &F,
    mut body: Stateful<Div>,
) -> Stateful<Div>
where
    F: Fn(ScheduledAction, &mut Window, &mut App) + Clone + 'static,
{
    let mut project_section = div()
        .flex()
        .flex_col()
        .gap_1()
        .child(widgets::field_label(theme, "项目"))
        .child(widgets::input_box(theme, view.directory));
    for (index, project) in view.projects.iter().enumerate() {
        let active = project.active;
        project_section = project_section.child(
            div()
                .id(format!("scheduled-project-{index}"))
                .flex()
                .items_center()
                .gap_2()
                .p_2()
                .rounded_md()
                .border_1()
                .border_color(if active {
                    theme.colors.accent
                } else {
                    theme.colors.hairline
                })
                .when(active, |el| el.bg(theme.colors.active_bg))
                .cursor_pointer()
                .hover(|style| style.bg(theme.colors.hover_bg))
                .on_click(click(on_action, ScheduledAction::ChooseProject(index)))
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(theme.colors.text_base)
                        .child(SharedString::from(project.name)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .truncate()
                        .text_size(px(11.))
                        .text_color(theme.colors.text_muted)
                        .child(SharedString::from(project.directory)),
                )
                .when(active, |el| {
                    el.child(
                        div()
                            .text_size(px(12.))
                            .text_color(theme.colors.success)
                            .child("✓"),
                    )
                }),
        );
    }

    let mut permission_section = div()
        .flex()
        .flex_col()
        .gap_2()
        .child(widgets::field_label(theme, "权限范围"));
    for (index, permission) in view.permissions.iter().enumerate() {
        let active = permission.active;
        permission_section = permission_section.child(
            div()
                .id(format!("scheduled-permission-{}", permission.label))
                .flex()
                .flex_col()
                .gap_0p5()
                .p_3()
                .rounded_md()
                .border_1()
                .border_color(if active {
                    theme.colors.accent
                } else {
                    theme.colors.hairline
                })
                .when(active, |el| el.bg(theme.colors.active_bg))
                .cursor_pointer()
                .hover(|style| style.bg(theme.colors.hover_bg))
                .on_click(click(
                    on_action,
                    ScheduledAction::ChoosePermission(index),
                ))
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(theme.colors.text_base)
                        .child(SharedString::from(permission.label)),
                )
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(theme.colors.text_muted)
                        .child(SharedString::from(permission.description)),
                ),
        );
    }

    body = body.child(project_section).child(
        div()
            .text_size(px(11.))
            .text_color(theme.colors.text_muted)
            .child("任务将在此项目的工作目录中运行。"),
    );
    body.child(permission_section)
}

fn frequency_row<F>(
    theme: &Theme,
    frequencies: &[FrequencyView<'_>],
    on_action: &F,
) -> Div
where
    F: Fn(ScheduledAction, &mut Window, &mut App) + Clone + 'static,
{
    let chips = frequencies.iter().enumerate().map(|(index, kind)| {
        let selected = kind.selected;
        div()
            .id(format!("scheduled-frequency-{}", kind.label))
            .h(px(28.))
            .px_3()
            .flex()
            .items_center()
            .rounded_md()
            .text_size(px(12.))
            .cursor_pointer()
            .when(selected, |el| {
                el.bg(theme.colors.active_bg)
                    .text_color(theme.colors.text_base)
            })
            .when(!selected, |el| {
                el.text_color(theme.colors.text_secondary)
                    .hover(|style| style.bg(theme.colors.hover_bg))
            })
            .on_click(click(on_action, ScheduledAction::ChooseFrequency(index)))
            .child(SharedString::from(kind.label))
    });
    div()
        .flex()
        .flex_wrap()
        .gap_1()
        .p_1()
        .rounded_md()
        .bg(theme.colors.raised_bg)
        .border_1()
        .border_color(theme.colors.hairline)
        .children(chips)
}
