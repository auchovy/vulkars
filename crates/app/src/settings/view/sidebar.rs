// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 设置弹窗左侧通道导航：仅服务提供商与模型两个分页。

use gpui::{App, Div, FontWeight, Stateful, Window, div, prelude::*, px};

use theme::Theme;
use ui::icons::Icon;

/// 左侧导航宽度；比主侧栏窄，给内容区留出阅读宽度。
const RAIL_WIDTH: f32 = 248.;

/// 设置分区，顺序与导航一致。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Providers,
    Models,
}

impl Section {
    /// 导航中的全部顺序。
    pub const ALL: [Self; 2] = [Self::Providers, Self::Models];

    /// 分区的中文标签；导航、页头与搜索结果共用。
    pub const fn label(self) -> &'static str {
        match self {
            Self::Providers => "提供商",
            Self::Models => "模型",
        }
    }

    /// 页头与导航项共用的一句话说明。
    pub const fn description(self) -> &'static str {
        match self {
            Self::Providers => "管理模型服务、API 密钥与自定义端点。",
            Self::Models => "配置默认模型与模型可见性。",
        }
    }

    /// 导航项图标。
    pub const fn icon(self) -> Icon {
        match self {
            Self::Providers => Icon::Globe,
            Self::Models => Icon::ToolModels,
        }
    }
}

/// 渲染设置导航栏；`provider_count` 与 `model_count` 显示在底部统计区。
pub fn render(
    theme: &Theme,
    active: Section,
    provider_count: usize,
    model_count: usize,
    on_select: impl Fn(Section, &mut Window, &mut App) + Clone + 'static,
) -> Stateful<Div> {
    let mut nav = div().flex().flex_col().gap(px(6.));
    for section in Section::ALL {
        nav = nav.child(nav_item(
            theme,
            section,
            section == active,
            on_select.clone(),
        ));
    }

    div()
        .id("settings-sidebar")
        .w(px(RAIL_WIDTH))
        .flex_shrink_0()
        .h_full()
        .min_h(px(0.))
        .border_r_1()
        .border_color(theme.colors.hairline)
        .bg(theme.colors.sidebar_bg)
        .flex()
        .flex_col()
        .p(px(16.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .px(px(6.))
                .pb(px(18.))
                .child(
                    div()
                        .size(px(32.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(8.))
                        .bg(theme.colors.active_bg)
                        .child(Icon::SettingsGear.view(16., theme.colors.accent)),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(
                            div()
                                .text_size(px(16.))
                                .line_height(px(22.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.colors.text_base)
                                .child("设置"),
                        )
                        .child(
                            div()
                                .text_size(px(11.))
                                .line_height(px(16.))
                                .text_color(theme.colors.text_muted)
                                .child("工作台配置"),
                        ),
                ),
        )
        .child(nav)
        .child(div().flex_1())
        .child(
            div()
                .border_t_1()
                .border_color(theme.colors.hairline)
                .pt(px(14.))
                .px(px(6.))
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(stat_line(theme, "可选提供商", provider_count))
                .child(stat_line(theme, "可用模型", model_count)),
        )
}

fn nav_item(
    theme: &Theme,
    section: Section,
    active: bool,
    on_select: impl Fn(Section, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let icon_color = if active {
        theme.colors.accent
    } else {
        theme.colors.text_secondary
    };
    div()
        .id(("settings-nav", section as usize))
        .relative()
        .w_full()
        .px(px(12.))
        .py(px(12.))
        .flex()
        .items_center()
        .gap(px(12.))
        .rounded(px(theme.layout.radius_card))
        .cursor_pointer()
        .when(active, |el| el.bg(theme.colors.active_bg))
        .when(!active, |el| {
            el.hover(|style| style.bg(theme.colors.hover_bg))
        })
        .when(active, |el| {
            el.child(
                div()
                    .absolute()
                    .left(px(0.))
                    .top(px(14.))
                    .bottom(px(14.))
                    .w(px(3.))
                    .rounded_full()
                    .bg(theme.colors.accent),
            )
        })
        .on_click(move |_, window, cx| on_select(section, window, cx))
        .child(
            div()
                .size(px(34.))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(9.))
                .bg(if active {
                    theme.colors.raised_bg
                } else {
                    theme.colors.active_bg
                })
                .child(section.icon().view(17., icon_color)),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(
                    div()
                        .text_size(px(14.))
                        .line_height(px(20.))
                        .font_weight(if active {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::MEDIUM
                        })
                        .text_color(if active {
                            theme.colors.text_base
                        } else {
                            theme.colors.text_secondary
                        })
                        .child(section.label()),
                )
                .child(
                    div()
                        .text_size(px(11.))
                        .line_height(px(16.))
                        .text_color(theme.colors.text_muted)
                        .child(section.description()),
                ),
        )
}

fn stat_line(theme: &Theme, label: &'static str, count: usize) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .child(
            div()
                .text_size(px(12.))
                .line_height(px(18.))
                .text_color(theme.colors.text_muted)
                .child(label),
        )
        .child(
            div()
                .text_size(px(12.))
                .line_height(px(18.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.colors.text_secondary)
                .child(count.to_string()),
        )
}
