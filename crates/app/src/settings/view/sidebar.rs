// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 设置弹窗左侧栏：搜索框与导航。

use gpui::{App, Div, FontWeight, KeyDownEvent, Stateful, Window, div, prelude::*, px};

use theme::{Theme, ui_rem};
use ui::icons::Icon;

use super::search::{self, SearchField};

/// 左侧栏宽度：比主侧栏窄，给内容区留出阅读宽度。
pub(crate) const RAIL_WIDTH: f32 = 188.;

/// 设置分区，顺序与导航一致。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    General,
    Providers,
}

impl Section {
    /// 导航中的全部顺序。
    pub const ALL: [Self; 2] = [Self::General, Self::Providers];

    /// 分区的中文标签；导航、页头与搜索结果共用。
    pub const fn label(self) -> &'static str {
        match self {
            Self::General => "通用",
            Self::Providers => "提供商",
        }
    }

    /// 导航项图标。
    pub const fn icon(self) -> Icon {
        match self {
            Self::General => Icon::SettingsGear,
            Self::Providers => Icon::Globe,
        }
    }
}

/// 渲染设置左侧栏：搜索框与导航。
pub fn render(
    theme: &Theme,
    active: Section,
    search: &SearchField<'_>,
    on_select: impl Fn(Section, &mut Window, &mut App) + Clone + 'static,
    on_search_key: impl Fn(&KeyDownEvent, &mut Window, &mut App) -> bool + 'static,
) -> Stateful<Div> {
    let mut nav = div().flex().flex_col().gap(px(2.));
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
        .flex()
        .flex_col()
        .rounded_bl(theme.layout.radius_dialog)
        .px(px(12.))
        .pt(px(8.))
        .pb(px(12.))
        .child(div().flex_shrink_0().child(search::render_search_field(
            theme,
            search,
            on_search_key,
        )))
        .child(
            div()
                .id("settings-nav-scroll")
                .flex_1()
                .min_h(px(0.))
                .mt(px(8.))
                .overflow_y_scroll()
                .child(nav),
        )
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
        .h(px(38.))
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
        .on_click(move |_, window, cx| on_select(section, window, cx))
        .child(section.icon().view(16., fg))
        .child(
            div()
                .text_size(ui_rem(13.))
                .line_height(ui_rem(20.))
                .font_weight(if active {
                    FontWeight::MEDIUM
                } else {
                    FontWeight::NORMAL
                })
                .text_color(fg)
                .child(section.label()),
        )
}
