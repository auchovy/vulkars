// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 设置弹窗左侧导航：分区顺序、分组标签与选中态。

use gpui::{AnyElement, App, Div, FontWeight, Stateful, Window, div, prelude::*, px};

use crate::theme::Theme;

/// 设置分区，顺序与导航一致。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    General,
    Appearance,
    Notifications,
    Keybinds,
    Permissions,
    Workspaces,
    Memory,
    Models,
    Providers,
    Servers,
    Trash,
    Experimental,
    About,
}

impl Section {
    /// 导航中的全部顺序。
    pub const ALL: [Self; 13] = [
        Self::General,
        Self::Appearance,
        Self::Notifications,
        Self::Keybinds,
        Self::Permissions,
        Self::Workspaces,
        Self::Memory,
        Self::Models,
        Self::Providers,
        Self::Servers,
        Self::Trash,
        Self::Experimental,
        Self::About,
    ];

    /// 分组起始下标与分组标题。
    const GROUPS: [(usize, &'static str); 3] = [(0, "偏好"), (5, "服务端"), (11, "关于")];

    /// 分区的中文标签；导航与搜索结果共用。
    pub const fn label(self) -> &'static str {
        match self {
            Self::General => "通用",
            Self::Appearance => "外观",
            Self::Keybinds => "快捷键",
            Self::Permissions => "权限",
            Self::Workspaces => "工作区",
            Self::Experimental => "实验",
            Self::Notifications => "通知",
            Self::Memory => "记忆",
            Self::Models => "模型",
            Self::Providers => "提供商",
            Self::Servers => "服务器",
            Self::Trash => "回收站",
            Self::About => "关于",
        }
    }
}

/// 渲染设置导航栏；点击分区时调用 `on_select`。
pub fn render(
    theme: &Theme,
    active: Section,
    on_select: impl Fn(Section, &mut Window, &mut App) + Clone + 'static,
) -> Stateful<Div> {
    let mut children: Vec<AnyElement> =
        Vec::with_capacity(Section::ALL.len() + Section::GROUPS.len() + 1);
    children.push(
        div()
            .px(theme.layout.menu_item_padding)
            .pb_2()
            .text_size(px(15.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(theme.colors.text_base)
            .child("设置")
            .into_any_element(),
    );

    for (index, section) in Section::ALL.into_iter().enumerate() {
        if let Some((_, label)) = Section::GROUPS.iter().find(|(start, _)| *start == index) {
            children.push(
                div()
                    .mt_2()
                    .px(theme.layout.menu_item_padding)
                    .text_size(px(11.))
                    .text_color(theme.colors.text_muted)
                    .child(*label)
                    .into_any_element(),
            );
        }
        children.push(
            nav_item(
                theme,
                section,
                section == active,
                index,
                on_select.clone(),
            )
            .into_any_element(),
        );
    }

    div()
        .id("settings-sidebar")
        .w(theme.layout.sidebar_width)
        .flex_shrink_0()
        .h_full()
        .min_h(px(0.))
        .overflow_y_scroll()
        .border_r_1()
        .border_color(theme.colors.hairline)
        .bg(theme.colors.sidebar_bg)
        .flex()
        .flex_col()
        .gap(px(2.))
        .p(px(12.))
        .children(children)
}

fn nav_item(
    theme: &Theme,
    section: Section,
    active: bool,
    index: usize,
    on_select: impl Fn(Section, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    div()
        .id(("settings-nav", index))
        .h(theme.layout.menu_item_height)
        .px(theme.layout.menu_item_padding)
        .flex()
        .items_center()
        .rounded(theme.layout.menu_item_radius)
        .text_size(px(13.))
        .cursor_pointer()
        .when(active, |el| {
            el.bg(theme.colors.active_bg)
                .text_color(theme.colors.text_base)
                .font_weight(FontWeight::MEDIUM)
        })
        .when(!active, |el| {
            el.text_color(theme.colors.text_secondary)
                .hover(|style| style.bg(theme.colors.hover_bg))
        })
        .on_click(move |_, window, cx| on_select(section, window, cx))
        .child(section.label())
}
