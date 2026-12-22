// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 权限请求停靠卡片。

use gpui::{AnyElement, App, Div, Stateful, Window, div, prelude::*, px, relative};

use theme::{Theme, ui_rem};

use super::DockAction;
use super::dock::{PermissionReplyView, action_button, dock_frame, dock_header};

pub struct PermissionDockView<'a> {
    pub request_id: &'a str,
    pub session_id: &'a str,
    pub action: &'a str,
    pub resources: &'a [String],
    pub responding: bool,
}

pub(super) fn render_dock<F>(
    theme: &Theme,
    view: &PermissionDockView<'_>,
    on_action: &F,
) -> AnyElement
where
    F: Fn(DockAction, &mut Window, &mut App) + Clone + 'static,
{
    let mut frame = dock_frame(theme);
    let subtitle = format!("会话 {}", view.session_id);
    frame = frame.child(dock_header(theme, "需要权限", Some(&subtitle)));
    frame = frame.child(
        div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(
                div()
                    .px(px(6.))
                    .py(px(2.))
                    .rounded(theme.layout.menu_item_radius)
                    .bg(theme.colors.active_bg)
                    .text_size(ui_rem(12.))
                    .text_color(theme.colors.text_base)
                    .child(view.action.to_owned()),
            )
            .children(view.resources.iter().map(|resource| {
                div()
                    .text_size(ui_rem(12.))
                    .line_height(relative(1.5))
                    .text_color(theme.colors.text_secondary)
                    .child(resource.to_owned())
                    .into_any_element()
            })),
    );
    if view.responding {
        frame = frame.child(
            div()
                .text_size(ui_rem(12.))
                .text_color(theme.colors.text_muted)
                .child("正在提交…"),
        );
    }
    frame = frame.child(
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(decision_button(
                theme,
                "permission-once",
                if view.responding {
                    "提交中…"
                } else {
                    "仅此一次"
                },
                true,
                !view.responding,
                view.request_id,
                PermissionReplyView::Once,
                on_action,
            ))
            .child(decision_button(
                theme,
                "permission-always",
                "始终允许",
                false,
                !view.responding,
                view.request_id,
                PermissionReplyView::Always,
                on_action,
            ))
            .child(decision_button(
                theme,
                "permission-reject",
                "拒绝",
                false,
                !view.responding,
                view.request_id,
                PermissionReplyView::Reject,
                on_action,
            )),
    );
    frame.into_any_element()
}

#[allow(clippy::too_many_arguments)]
fn decision_button<F>(
    theme: &Theme,
    id: &'static str,
    label: &'static str,
    primary: bool,
    enabled: bool,
    request_id: &str,
    reply: PermissionReplyView,
    on_action: &F,
) -> Stateful<Div>
where
    F: Fn(DockAction, &mut Window, &mut App) + Clone + 'static,
{
    let on_action = on_action.clone();
    let request_id = request_id.to_owned();
    action_button(theme, id, label, primary, enabled, move |_, window, cx| {
        on_action(
            DockAction::Permission {
                request_id: request_id.clone(),
                reply,
            },
            window,
            cx,
        );
    })
}
