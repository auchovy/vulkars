// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 服务器注册表视觉：健康指示、服务器行、行尾菜单与添加按钮。

use gpui::{Div, FontWeight, div, prelude::*, px};

use crate::theme::Theme;

/// 健康状态指示的视觉类型。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HealthIndicator {
    Healthy,
    Unreachable,
    Auth,
    Connecting,
    Incompatible,
    Unknown,
}

impl HealthIndicator {
    pub fn label(self) -> &'static str {
        match self {
            Self::Healthy => "已连接",
            Self::Unreachable => "无法连接",
            Self::Auth => "需要身份验证",
            Self::Connecting => "正在连接",
            Self::Incompatible => "版本不兼容",
            Self::Unknown => "未知状态",
        }
    }
}

/// 服务器健康圆点。
pub fn health_indicator(theme: &Theme, indicator: HealthIndicator) -> Div {
    let color = match indicator {
        HealthIndicator::Healthy => theme.colors.success,
        HealthIndicator::Unreachable | HealthIndicator::Incompatible => theme.colors.accent,
        HealthIndicator::Auth | HealthIndicator::Connecting | HealthIndicator::Unknown => {
            theme.colors.icon_secondary
        }
    };
    let dot_color = match indicator {
        HealthIndicator::Unknown => theme.colors.main_bg,
        _ => color,
    };
    let border = match indicator {
        HealthIndicator::Unknown => theme.colors.icon_secondary,
        _ => dot_color,
    };

    div()
        .w(px(16.))
        .h(px(18.))
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .w(px(6.))
                .h(px(6.))
                .rounded(px(3.))
                .bg(dot_color)
                .border(px(1.))
                .border_color(border),
        )
}

/// 服务器名称与提示文案。
pub fn server_label(theme: &Theme, name: &str, hint: Option<&str>) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(4.))
        .min_w(px(0.))
        .child(
            div()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_size(px(13.))
                .text_color(theme.colors.text_base)
                .child(name.to_string()),
        )
        .when_some(hint.map(str::to_string), |el, hint| {
            el.child(
                div()
                    .flex_shrink_0()
                    .whitespace_nowrap()
                    .text_size(px(12.))
                    .text_color(theme.colors.text_muted)
                    .child(format!("· {hint}")),
            )
        })
}

/// 服务器列表行视图。
pub struct ServerRowView<'a> {
    pub label: &'a str,
    pub hint: Option<&'a str>,
    pub url: &'a str,
    pub selected: bool,
    pub hidden: bool,
    pub indicator: HealthIndicator,
    /// 非隐藏且不健康时显示在行尾的状态文案。
    pub status: Option<&'a str>,
}

/// 服务器列表中的一行：健康指示、名称、地址与隐藏标记。
pub fn server_row(theme: &Theme, view: &ServerRowView<'_>) -> Div {
    div()
        .w_full()
        .min_h(px(40.))
        .px(px(10.))
        .py(px(6.))
        .flex()
        .flex_row()
        .items_start()
        .gap(px(8.))
        .rounded(theme.layout.menu_item_radius)
        .when(view.selected, |el| el.bg(theme.colors.active_bg))
        .hover(|style| style.bg(theme.colors.hover_bg))
        .child(health_indicator(theme, view.indicator))
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(server_label(theme, view.label, view.hint))
                .when(!view.url.is_empty(), |el| {
                    el.child(
                        div()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .text_size(px(11.))
                            .text_color(theme.colors.text_muted)
                            .child(view.url.to_string()),
                    )
                }),
        )
        .when_some(view.status, |el, status| {
            el.child(
                div()
                    .flex_shrink_0()
                    .text_size(px(11.))
                    .text_color(theme.colors.text_secondary)
                    .child(status.to_string()),
            )
        })
        .when(view.hidden, |el| {
            el.child(
                div()
                    .flex_shrink_0()
                    .text_size(px(11.))
                    .text_color(theme.colors.text_muted)
                    .child("已隐藏"),
            )
        })
}

/// 行尾更多操作菜单视图；各项是否出现由调用方算好。
pub struct ServerRowMenuView {
    pub edit_enabled: bool,
    pub hidden: bool,
    pub can_hide: bool,
    pub can_remove: bool,
}

/// 行尾的更多操作菜单视图（编辑、显示/隐藏、移除）。
pub fn server_row_menu(theme: &Theme, view: &ServerRowMenuView) -> Div {
    let edit_color = if view.edit_enabled {
        theme.colors.menu_bar_text
    } else {
        theme.colors.text_muted
    };

    div()
        .flex()
        .flex_col()
        .gap(px(2.))
        .p(px(6.))
        .rounded(theme.layout.menu_radius)
        .bg(theme.colors.menu_bg)
        .border(px(1.))
        .border_color(theme.colors.menu_border)
        .shadow(theme.menu_shadow())
        .child(
            div()
                .px(theme.layout.menu_item_padding)
                .py(px(4.))
                .text_size(px(11.))
                .text_color(theme.colors.text_muted)
                .child("服务器"),
        )
        .child(menu_item(theme, "编辑", edit_color, view.edit_enabled))
        .when(view.hidden, |el| {
            el.child(menu_item(
                theme,
                "在目录列表中显示",
                theme.colors.menu_bar_text,
                true,
            ))
        })
        .when(!view.hidden && view.can_hide, |el| {
            el.child(menu_item(
                theme,
                "在目录列表中隐藏",
                theme.colors.menu_bar_text,
                true,
            ))
        })
        .when(view.can_remove, |el| {
            el.child(
                div()
                    .w_full()
                    .h(px(1.))
                    .my(px(4.))
                    .bg(theme.colors.menu_separator),
            )
            .child(menu_item(
                theme,
                "移除",
                theme.colors.menu_bar_text,
                true,
            ))
        })
}

fn menu_item(theme: &Theme, label: &str, color: gpui::Rgba, enabled: bool) -> Div {
    div()
        .px(theme.layout.menu_item_padding)
        .py(px(5.))
        .flex()
        .items_center()
        .rounded(theme.layout.menu_item_radius)
        .text_size(px(13.))
        .text_color(color)
        .when(enabled, |el| {
            el.hover(|style| style.bg(theme.colors.menu_item_hover))
        })
        .child(label.to_string())
}

/// “添加服务器”按钮视图；有插件贡献项时显示为菜单。
pub fn add_server_menu(theme: &Theme, extra_items: &[String], compact: bool) -> Div {
    let button_label = if compact { "添加" } else { "添加服务器" };

    div()
        .flex()
        .flex_col()
        .gap(px(4.))
        .child(
            div()
                .h(px(30.))
                .px(px(12.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(theme.layout.menu_item_radius)
                .bg(theme.colors.accent)
                .text_color(theme.colors.main_bg)
                .text_size(px(12.))
                .font_weight(FontWeight::MEDIUM)
                .cursor_pointer()
                .hover(|style| style.opacity(0.9))
                .child(button_label.to_string()),
        )
        .when(!extra_items.is_empty(), |el| {
            el.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .p(px(6.))
                    .rounded(theme.layout.menu_radius)
                    .bg(theme.colors.menu_bg)
                    .border(px(1.))
                    .border_color(theme.colors.menu_border)
                    .shadow(theme.menu_shadow())
                    .child(menu_item(
                        theme,
                        "添加服务器",
                        theme.colors.menu_bar_text,
                        true,
                    ))
                    .children(extra_items.iter().map(|item| {
                        menu_item(theme, item, theme.colors.menu_bar_text, true)
                    })),
            )
        })
}

/// 插件贡献的服务器行内容（无插件时为普通行）。
pub fn plugin_server_row(theme: &Theme, name: &str, indicator: HealthIndicator) -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.))
        .px(px(10.))
        .py(px(6.))
        .rounded(theme.layout.menu_item_radius)
        .hover(|style| style.bg(theme.colors.hover_bg))
        .child(health_indicator(theme, indicator))
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_size(px(13.))
                .text_color(theme.colors.text_base)
                .child(name.to_string()),
        )
}
