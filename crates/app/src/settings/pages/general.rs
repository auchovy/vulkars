// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 通用设置分页：外观、字体字号、工作步骤展示与常规偏好。

use gpui::{
    AnyElement, ClickEvent, Context, Div, IntoElement, MouseDownEvent, Stateful, div, prelude::*,
    px,
};

use theme::Theme;
use ui::icons::Icon;
use ui::widgets::{
    BadgeVariant, TextInputView, badge, choice_card, select, subtle_button, switch, text_input,
};

use crate::settings::Screen;
use crate::settings::model::{
    CollapseTiming, ColorScheme, FollowUpBehavior, ReduceMotion, Settings, TimelineWidth,
    TranscriptView, WorkspaceDefaultDestination,
};
use crate::settings::screen::{FontTarget, GeneralDropdown};
use crate::settings::view::{divider, group_title, setting_row};

pub(crate) fn render(screen: &Screen, theme: &Theme, cx: &mut Context<Screen>) -> AnyElement {
    let appearance = screen.settings().appearance.clone();
    let general = screen.settings().general.clone();
    let workspaces = screen.settings().workspaces.clone();
    let permissions = screen.settings().permissions.clone();
    let opened = screen.open_dropdown();

    let color_scheme = appearance_cards(theme, appearance.color_scheme, cx);

    let interface_font = setting_row(
        theme,
        "界面字体",
        "选择整个界面使用的字体，留空使用默认字体。",
    )
    .child(font_control(
        screen,
        theme,
        FontControl {
            target: FontTarget::Interface,
            id: "settings-interface-font",
            reset_id: "settings-interface-font-reset",
            placeholder: "默认字体",
            value: &appearance.sans,
        },
        cx,
    ));

    let code_font = setting_row(
        theme,
        "代码字体",
        "选择代码块与行内代码使用的等宽字体，留空使用默认字体。",
    )
    .child(font_control(
        screen,
        theme,
        FontControl {
            target: FontTarget::Code,
            id: "settings-code-font",
            reset_id: "settings-code-font-reset",
            placeholder: "默认等宽字体",
            value: &appearance.mono,
        },
        cx,
    ));

    let ui_font_size =
        setting_row(theme, "界面字号", "调整界面文字的大小。").child(select_setting(
            theme,
            "settings-ui-font-size",
            GeneralDropdown::UiFontSize,
            &[("12", 12.0), ("13", 13.0), ("14", 14.0), ("16", 16.0)],
            appearance.ui_font_size,
            opened == Some(GeneralDropdown::UiFontSize),
            cx,
            |settings, value| settings.appearance.ui_font_size = value,
        ));

    let font_size =
        setting_row(theme, "正文字号", "调整对话正文的文字大小。").child(select_setting(
            theme,
            "settings-font-size",
            GeneralDropdown::FontSize,
            &[("12", 12.0), ("13", 13.0), ("14", 14.0), ("16", 16.0)],
            appearance.font_size,
            opened == Some(GeneralDropdown::FontSize),
            cx,
            |settings, value| settings.appearance.font_size = value,
        ));

    let reduce_motion =
        setting_row(theme, "减少动态效果", "减少动画，或跟随系统设置。").child(select_setting(
            theme,
            "settings-reduce-motion",
            GeneralDropdown::ReduceMotion,
            &[
                ("跟随系统", ReduceMotion::System),
                ("总是减少", ReduceMotion::Always),
                ("不减少", ReduceMotion::Never),
            ],
            appearance.reduce_motion,
            opened == Some(GeneralDropdown::ReduceMotion),
            cx,
            |settings, value| settings.appearance.reduce_motion = value,
        ));

    let transcript_view = setting_row(
        theme,
        "工作步骤展示",
        "选择每轮工作展开前显示的步骤内容量。",
    )
    .child(select_setting(
        theme,
        "settings-transcript-view",
        GeneralDropdown::TranscriptView,
        &[
            ("精简", TranscriptView::Compact),
            ("标准", TranscriptView::Standard),
            ("详细", TranscriptView::Detailed),
            ("完整", TranscriptView::Verbose),
        ],
        general.transcript_view,
        opened == Some(GeneralDropdown::TranscriptView),
        cx,
        |settings, value| settings.general.transcript_view = value,
    ));

    let timeline_width =
        setting_row(theme, "时间轴宽度", "控制对话时间轴的列宽。").child(select_setting(
            theme,
            "settings-timeline-width",
            GeneralDropdown::TimelineWidth,
            &[
                ("聚焦", TimelineWidth::Focused),
                ("舒适", TimelineWidth::Comfortable),
                ("宽屏", TimelineWidth::Wide),
            ],
            general.timeline_width,
            opened == Some(GeneralDropdown::TimelineWidth),
            cx,
            |settings, value| settings.general.timeline_width = value,
        ));

    let collapse_timing = setting_row(
        theme,
        "折叠工作",
        "已结束的一轮何时折叠其工作：完成时立即折叠，或在你发送下一条消息时折叠。",
    )
    .child(select_setting(
        theme,
        "settings-collapse-timing",
        GeneralDropdown::CollapseTiming,
        &[
            ("完成时", CollapseTiming::Completion),
            ("下一条", CollapseTiming::NextInput),
        ],
        general.collapse_timing,
        opened == Some(GeneralDropdown::CollapseTiming),
        cx,
        |settings, value| settings.general.collapse_timing = value,
    ));

    let show_custom_agents = setting_row(
        theme,
        "显示智能体",
        "在输入框中切换智能体。隐藏时默认使用 Build 智能体。",
    )
    .child(switch_setting(
        theme,
        "settings-show-custom-agents",
        general.show_custom_agents,
        cx,
        |settings, value| settings.general.show_custom_agents = value,
    ));

    let language = setting_row(theme, "语言", "更改 Vulkara 的显示语言。").child(badge(
        theme,
        "简体中文",
        BadgeVariant::Subtle,
    ));

    let default_destination =
        setting_row(theme, "默认环境", "选择新会话的启动位置。").child(select_setting(
            theme,
            "settings-workspace-destination",
            GeneralDropdown::DefaultDestination,
            &[
                ("本地目录", WorkspaceDefaultDestination::Local),
                ("新工作区", WorkspaceDefaultDestination::New),
            ],
            workspaces.default_destination,
            opened == Some(GeneralDropdown::DefaultDestination),
            cx,
            |settings, value| settings.workspaces.default_destination = value,
        ));

    let auto_approve = setting_row(
        theme,
        "自动接受权限",
        "无需询问即可批准权限请求。项目可在其设置中覆盖此行为。",
    )
    .child(switch_setting(
        theme,
        "settings-auto-accept-permissions",
        permissions.auto_approve,
        cx,
        |settings, value| settings.permissions.auto_approve = value,
    ));

    let follow_up = setting_row(
        theme,
        "后续消息行为",
        "智能体工作时，新消息是加入队列还是立即引导。",
    )
    .child(select_setting(
        theme,
        "settings-follow-up-behavior",
        GeneralDropdown::FollowUpBehavior,
        &[
            ("加入队列", FollowUpBehavior::Kinbox),
            ("引导", FollowUpBehavior::Steer),
        ],
        general.follow_up_behavior,
        opened == Some(GeneralDropdown::FollowUpBehavior),
        cx,
        |settings, value| settings.general.follow_up_behavior = value,
    ));

    let groups = [
        (
            "外观",
            vec![
                color_scheme.into_any_element(),
                interface_font.into_any_element(),
                code_font.into_any_element(),
                ui_font_size.into_any_element(),
                font_size.into_any_element(),
                reduce_motion.into_any_element(),
            ],
        ),
        (
            "界面",
            vec![
                transcript_view.into_any_element(),
                timeline_width.into_any_element(),
                collapse_timing.into_any_element(),
                show_custom_agents.into_any_element(),
            ],
        ),
        (
            "常规",
            vec![
                language.into_any_element(),
                default_destination.into_any_element(),
                auto_approve.into_any_element(),
                follow_up.into_any_element(),
            ],
        ),
    ];

    div()
        .flex()
        .flex_col()
        .pt(px(8.))
        .pb(px(24.))
        .children(
            groups
                .into_iter()
                .map(|(title, rows)| section(theme, title, rows)),
        )
        .into_any_element()
}

fn section(theme: &Theme, title: &'static str, rows: Vec<AnyElement>) -> AnyElement {
    let mut children: Vec<AnyElement> = vec![group_title(theme, title).into_any_element()];
    for (index, row) in rows.into_iter().enumerate() {
        if index > 0 {
            children.push(divider(theme).into_any_element());
        }
        children.push(row);
    }
    div()
        .flex()
        .flex_col()
        .pt(px(8.))
        .children(children)
        .into_any_element()
}

/// 外观选择：三张等宽大卡片，图标在上、标签在下，整卡可点击。
fn appearance_cards(theme: &Theme, current: ColorScheme, cx: &mut Context<Screen>) -> Div {
    let items = [
        (
            "settings-color-light",
            Icon::Sun,
            "浅色",
            ColorScheme::Light,
        ),
        ("settings-color-dark", Icon::Moon, "深色", ColorScheme::Dark),
        (
            "settings-color-system",
            Icon::NewMonitor,
            "跟随系统",
            ColorScheme::System,
        ),
    ];
    div()
        .w_full()
        .flex()
        .gap(px(12.))
        .py(px(14.))
        .children(items.into_iter().map(|(id, icon, label, value)| {
            choice_card(
                theme,
                id,
                icon,
                label,
                current == value,
                cx.listener(move |screen, _: &ClickEvent, _, cx| {
                    screen.edit_settings(|settings| {
                        settings.appearance.color_scheme = value;
                    });
                    cx.notify();
                }),
            )
        }))
}

fn select_setting<T: Copy + PartialEq + 'static>(
    theme: &Theme,
    id: &'static str,
    dropdown: GeneralDropdown,
    options: &[(&str, T)],
    current: T,
    open: bool,
    cx: &mut Context<Screen>,
    apply: fn(&mut Settings, T),
) -> Stateful<Div> {
    let selected = options
        .iter()
        .position(|(_, value)| *value == current)
        .unwrap_or(0);
    let labels: Vec<&str> = options.iter().map(|(label, _)| *label).collect();
    let values: Vec<T> = options.iter().map(|(_, value)| *value).collect();
    let weak = cx.weak_entity();
    select(
        theme,
        id,
        labels.get(selected).copied().unwrap_or(""),
        open,
        &labels,
        selected,
        cx.listener(move |screen, _: &MouseDownEvent, _, cx| {
            screen.toggle_dropdown(dropdown);
            cx.notify();
        }),
        move |index, _, cx| {
            let Some(value) = values.get(index).copied() else {
                return;
            };
            let _ = weak.update(cx, |screen, cx| {
                screen.edit_settings(|settings| apply(settings, value));
                screen.close_dropdown();
                cx.notify();
            });
        },
        cx.listener(|screen, _: &MouseDownEvent, _, cx| {
            screen.close_dropdown();
            cx.notify();
        }),
    )
}

fn switch_setting(
    theme: &Theme,
    id: &'static str,
    checked: bool,
    cx: &mut Context<Screen>,
    apply: fn(&mut Settings, bool),
) -> Stateful<Div> {
    switch(
        theme,
        id,
        "",
        checked,
        false,
        cx.listener(move |screen, _: &ClickEvent, _, cx| {
            screen.edit_settings(|settings| apply(settings, !checked));
            cx.notify();
        }),
    )
}

/// 字体族输入框的静态配置；`value` 为设置里保存的字体族文本。
struct FontControl<'a> {
    target: FontTarget,
    id: &'static str,
    reset_id: &'static str,
    placeholder: &'static str,
    value: &'a str,
}

fn font_control(
    screen: &Screen,
    theme: &Theme,
    control: FontControl<'_>,
    cx: &mut Context<Screen>,
) -> Div {
    let entity = cx.entity();
    let weak = entity.downgrade();
    let state = screen.font_input_state(control.target);
    let target = control.target;
    let input = text_input(
        theme,
        &TextInputView {
            id: control.id,
            value: control.value,
            placeholder: control.placeholder,
            focus: screen.font_focus(target),
            masked: false,
            invalid: false,
            state: &state,
        },
        entity,
        move |event, _, cx| {
            weak.update(cx, |screen, cx| {
                let handled = screen.font_field_key(target, event, cx);
                if handled {
                    cx.notify();
                }
                handled
            })
            .unwrap_or(false)
        },
    );
    let mut controls = div()
        .flex()
        .items_center()
        .gap(px(8.))
        .child(div().w(px(200.)).child(input));
    if !control.value.trim().is_empty() {
        controls = controls.child(subtle_button(
            theme,
            control.reset_id,
            "恢复默认",
            cx.listener(move |screen, _: &ClickEvent, _, cx| {
                screen.edit_settings(|settings| match target {
                    FontTarget::Interface => settings.appearance.sans.clear(),
                    FontTarget::Code => settings.appearance.mono.clear(),
                });
                cx.notify();
            }),
        ));
    }
    controls
}
