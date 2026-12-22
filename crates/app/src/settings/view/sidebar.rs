// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 设置弹窗左侧栏：返回应用、搜索框与导航。

use gpui::{App, ClickEvent, Div, FontWeight, KeyDownEvent, Stateful, Window, div, prelude::*, px};

use theme::Theme;
use ui::icons::Icon;

use super::search::{self, SearchField};

/// 左侧栏宽度：比主侧栏窄，给内容区留出阅读宽度。
const RAIL_WIDTH: f32 = 236.;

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

/// 渲染设置左侧栏：返回应用、搜索框与导航。
pub fn render(
    theme: &Theme,
    active: Section,
    search: &SearchField<'_>,
    on_select: impl Fn(Section, &mut Window, &mut App) + Clone + 'static,
    on_search_key: impl Fn(&KeyDownEvent, &mut Window, &mut App) + 'static,
    on_back: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let mut nav = div().flex().flex_col().gap(px(2.));
    nav = nav.child(group_label(theme, "服务端"));
    for (index, section) in Section::ALL.into_iter().enumerate() {
        nav = nav.child(nav_item(
            theme,
            section,
            section == active,
            index,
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
        .px(px(12.))
        .py(px(12.))
        .child(back_button(theme, on_back))
        .child(
            div()
                .flex_shrink_0()
                .mt(px(8.))
                .child(search::render_search_field(theme, search, on_search_key)),
        )
        .child(
            div()
                .id("settings-nav-scroll")
                .flex_1()
                .min_h(px(0.))
                .mt(px(10.))
                .overflow_y_scroll()
                .child(nav),
        )
}

fn back_button(
    theme: &Theme,
    on_back: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    div()
        .id("settings-back")
        .flex_shrink_0()
        .h(px(34.))
        .px(px(10.))
        .flex()
        .items_center()
        .gap(px(8.))
        .rounded(theme.layout.menu_item_radius)
        .cursor_pointer()
        .text_size(px(13.))
        .line_height(px(20.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme.colors.text_secondary)
        .hover(|style| {
            style
                .bg(theme.colors.hover_bg)
                .text_color(theme.colors.text_base)
        })
        .on_click(on_back)
        .child(Icon::NewOutlineArrowLeft.view(16., theme.colors.text_secondary))
        .child("返回应用")
}

fn group_label(theme: &Theme, label: &'static str) -> Div {
    div()
        .h(px(28.))
        .px(px(10.))
        .flex()
        .items_center()
        .text_size(px(12.))
        .line_height(px(18.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme.colors.text_muted)
        .child(label)
}

fn nav_item(
    theme: &Theme,
    section: Section,
    active: bool,
    index: usize,
    on_select: impl Fn(Section, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let fg = if active {
        theme.colors.text_base
    } else {
        theme.colors.text_secondary
    };
    div()
        .id(("settings-nav", index))
        .relative()
        .h(px(34.))
        .px(px(10.))
        .flex()
        .items_center()
        .gap(px(10.))
        .rounded(theme.layout.menu_item_radius)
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
                    .top(px(8.))
                    .bottom(px(8.))
                    .w(px(2.))
                    .rounded_full()
                    .bg(theme.colors.accent),
            )
        })
        .on_click(move |_, window, cx| on_select(section, window, cx))
        .child(section.icon().view(16., fg))
        .child(
            div()
                .text_size(px(13.))
                .line_height(px(20.))
                .font_weight(if active {
                    FontWeight::MEDIUM
                } else {
                    FontWeight::NORMAL
                })
                .text_color(fg)
                .child(section.label()),
        )
}
