// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 通用设置分页（对应 `packages/app/src/settings/general/general.tsx`）。

use gpui::{AnyElement, Context, IntoElement, prelude::*};

use ui::theme::Theme;

use crate::settings::model::{
    CollapseTiming, FollowUpBehavior, TimelineWidth, TranscriptView, WorkspaceDefaultDestination,
};
use crate::settings::Screen;

use super::{chip, page_body, page_header, row, section, segmented, toggle};

pub(crate) fn render(screen: &Screen, theme: &Theme, cx: &mut Context<Screen>) -> AnyElement {
    let general = screen.settings().general.clone();
    let workspaces = screen.settings().workspaces.clone();
    let permissions = screen.settings().permissions.clone();

    let language = row(theme, "语言", "更改 Vulkara 的显示语言").child(chip(theme, "简体中文"));

    let default_destination = row(theme, "默认环境", "选择新会话的启动位置").child(segmented(
        theme,
        "settings-workspace-destination",
        workspaces.default_destination,
        &[
            (WorkspaceDefaultDestination::Local, "本地目录"),
            (WorkspaceDefaultDestination::New, "新建工作区"),
        ],
        |screen, value| screen.edit_settings(|s| s.workspaces.default_destination = value),
        cx,
    ));

    let auto_approve = row(
        theme,
        "自动接受权限",
        "无需询问即可批准权限请求。项目可在其设置中覆盖此行为。",
    )
    .child(toggle(
        theme,
        ("settings-auto-accept-permissions", 0),
        permissions.auto_approve,
        |screen, value| screen.edit_settings(|s| s.permissions.auto_approve = value),
        cx,
    ));

    let follow_up = row(
        theme,
        "后续消息行为",
        "智能体工作时，新消息是加入队列还是立即引导。",
    )
    .child(segmented(
        theme,
        "settings-follow-up-behavior",
        general.follow_up_behavior,
        &[
            (FollowUpBehavior::Kinbox, "加入队列"),
            (FollowUpBehavior::Steer, "引导"),
        ],
        |screen, value| screen.edit_settings(|s| s.general.follow_up_behavior = value),
        cx,
    ));

    let show_custom_agents = row(
        theme,
        "显示智能体",
        "在输入框中切换智能体。隐藏时默认使用 Build 智能体。",
    )
    .child(toggle(
        theme,
        ("settings-show-custom-agents", 0),
        general.show_custom_agents,
        |screen, value| screen.edit_settings(|s| s.general.show_custom_agents = value),
        cx,
    ));

    let transcript_view = row(
        theme,
        "工作详情",
        "选择每轮工作在展开前显示多少内容。",
    )
    .child(segmented(
        theme,
        "settings-transcript-view",
        general.transcript_view,
        &[
            (TranscriptView::Compact, "精简"),
            (TranscriptView::Standard, "标准"),
            (TranscriptView::Detailed, "详细"),
            (TranscriptView::Verbose, "完整"),
        ],
        |screen, value| screen.edit_settings(|s| s.general.transcript_view = value),
        cx,
    ));

    let timeline_width = row(theme, "时间轴宽度", "控制对话时间轴的列宽。").child(segmented(
        theme,
        "settings-timeline-width",
        general.timeline_width,
        &[
            (TimelineWidth::Focused, "聚焦"),
            (TimelineWidth::Comfortable, "舒适"),
            (TimelineWidth::Wide, "宽屏"),
        ],
        |screen, value| screen.edit_settings(|s| s.general.timeline_width = value),
        cx,
    ));

    let collapse_timing = row(
        theme,
        "折叠工作",
        "已结束的一轮何时折叠其工作：立即，或在你发送下一条消息时。",
    )
    .child(segmented(
        theme,
        "settings-collapse-timing",
        general.collapse_timing,
        &[
            (CollapseTiming::Completion, "完成时"),
            (CollapseTiming::NextInput, "发送下一条消息时"),
        ],
        |screen, value| screen.edit_settings(|s| s.general.collapse_timing = value),
        cx,
    ));

    let pinch_zoom = row(theme, "双指缩放", "允许使用触控板双指捏合和 Ctrl+滚轮手势缩放").child(
        toggle(
            theme,
            ("settings-pinch-zoom", 0),
            screen.pinch_zoom,
            |screen, value| screen.pinch_zoom = value,
            cx,
        ),
    );

    let spellcheck = row(theme, "拼写检查", "输入时为拼错的单词加下划线").child(toggle(
        theme,
        ("settings-spellcheck", 0),
        screen.spellcheck,
        |screen, value| screen.spellcheck = value,
        cx,
    ));

    page_body(vec![
        page_header(
            theme,
            "通用",
            "管理 Vulkara 的常规偏好、界面行为与输入体验。",
        )
        .into_any_element(),
        section(
            theme,
            Some("常规"),
            vec![
                language.into_any_element(),
                default_destination.into_any_element(),
                auto_approve.into_any_element(),
                follow_up.into_any_element(),
            ],
        )
        .into_any_element(),
        section(
            theme,
            Some("界面"),
            vec![
                show_custom_agents.into_any_element(),
                transcript_view.into_any_element(),
                timeline_width.into_any_element(),
                collapse_timing.into_any_element(),
            ],
        )
        .into_any_element(),
        section(
            theme,
            Some("输入"),
            vec![pinch_zoom.into_any_element(), spellcheck.into_any_element()],
        )
        .into_any_element(),
    ])
    .into_any_element()
}
