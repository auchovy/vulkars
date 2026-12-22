// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 探索页屏幕：市场浏览、搜索与详情（对应 `packages/app/src/explore/market.tsx`、`plugins.tsx`、`skills.tsx`）。

use gpui::{ClickEvent, Context, Entity, FocusHandle, IntoElement, KeyDownEvent, Render, Window};

use theme::Theme;
use ui::widgets::SegmentedDrag;

use crate::navigation::{Navigation, Route};

use super::catalog::{
    CatalogPlugin, CatalogSkill, ExploreSection, InstalledSkill, MarketEntry, MarketGroup,
    PluginInfo, explore_groups,
};
use super::view::{self, ExploreAction, ExploreView};

pub struct Screen {
    navigation: Entity<Navigation>,
    section: ExploreSection,
    query: String,
    selected_id: Option<String>,
    segmented_drag: Option<SegmentedDrag>,
    search_focus: FocusHandle,
    installed_plugins: Vec<PluginInfo>,
    installed_skills: Vec<InstalledSkill>,
    catalog_plugins: Vec<CatalogPlugin>,
    catalog_skills: Vec<CatalogSkill>,
}

impl Screen {
    pub fn new(cx: &mut Context<Self>, navigation: Entity<Navigation>) -> Self {
        let (section, selected_id) = match navigation.read(cx).route() {
            Route::Explore { section, id } => {
                (ExploreSection::from_route(section.as_deref()), id.clone())
            }
            _ => (ExploreSection::Plugins, None),
        };

        let screen = Self {
            navigation,
            section,
            query: String::new(),
            selected_id,
            segmented_drag: None,
            search_focus: cx.focus_handle(),
            installed_plugins: Vec::new(),
            installed_skills: Vec::new(),
            catalog_plugins: Vec::new(),
            catalog_skills: Vec::new(),
        };

        cx.observe(&screen.navigation, |this, navigation, cx| {
            let route = navigation.read(cx).route().clone();
            this.sync_route(&route, cx);
        })
        .detach();

        screen
    }

    /// 服务端插件列表返回后替换已安装插件。
    pub fn set_installed_plugins(&mut self, plugins: Vec<PluginInfo>, cx: &mut Context<Self>) {
        self.installed_plugins = plugins;
        cx.notify();
    }

    /// 服务端技能列表返回后替换已安装技能。
    pub fn set_installed_skills(&mut self, skills: Vec<InstalledSkill>, cx: &mut Context<Self>) {
        self.installed_skills = skills;
        cx.notify();
    }

    /// 插件市场目录返回后替换可安装插件。
    pub fn set_catalog_plugins(&mut self, plugins: Vec<CatalogPlugin>, cx: &mut Context<Self>) {
        self.catalog_plugins = plugins;
        cx.notify();
    }

    /// 技能市场目录返回后替换可发现技能。
    pub fn set_catalog_skills(&mut self, skills: Vec<CatalogSkill>, cx: &mut Context<Self>) {
        self.catalog_skills = skills;
        cx.notify();
    }

    fn sync_route(&mut self, route: &Route, cx: &mut Context<Self>) {
        let Route::Explore { section, id } = route else {
            return;
        };

        let next_section = ExploreSection::from_route(section.as_deref());
        let changed = self.section != next_section || self.selected_id != *id;

        if changed {
            self.section = next_section;
            self.selected_id = id.clone();
            self.segmented_drag = None;
            cx.notify();
        }
    }

    fn open_section(&mut self, section: ExploreSection, cx: &mut Context<Self>) {
        if self.section == section {
            return;
        }

        self.section = section;
        self.selected_id = None;
        self.query.clear();
        self.navigation.update(cx, |navigation, cx| {
            navigation.navigate(
                Route::Explore {
                    section: Some(section.id().to_string()),
                    id: None,
                },
                cx,
            );
        });
        cx.notify();
    }

    fn select_entry(&mut self, id: String, cx: &mut Context<Self>) {
        if self.selected_id.as_deref() == Some(id.as_str()) {
            return;
        }

        self.selected_id = Some(id.clone());
        let section = self.section;
        self.navigation.update(cx, |navigation, cx| {
            navigation.navigate(
                Route::Explore {
                    section: Some(section.id().to_string()),
                    id: Some(id),
                },
                cx,
            );
        });
        cx.notify();
    }

    fn close_detail(&mut self, cx: &mut Context<Self>) {
        if self.selected_id.is_none() {
            return;
        }

        self.selected_id = None;
        let section = self.section;
        self.navigation.update(cx, |navigation, cx| {
            navigation.navigate(
                Route::Explore {
                    section: Some(section.id().to_string()),
                    id: None,
                },
                cx,
            );
        });
        cx.notify();
    }

    fn groups(&self) -> Vec<MarketGroup> {
        explore_groups(
            self.section,
            &self.installed_plugins,
            &self.installed_skills,
            true,
            &self.catalog_plugins,
            &self.catalog_skills,
            &self.query,
        )
    }

    fn selected_entry<'a>(&self, groups: &'a [MarketGroup]) -> Option<&'a MarketEntry> {
        let id = self.selected_id.as_deref()?;

        groups
            .iter()
            .flat_map(|group| group.sections.iter())
            .flat_map(|section| section.entries.iter())
            .find(|entry| entry.id == id)
    }

    fn entry_id_at(&self, index: usize) -> Option<String> {
        self.groups()
            .into_iter()
            .flat_map(|group| group.sections)
            .flat_map(|section| section.entries)
            .nth(index)
            .map(|entry| entry.id)
    }

    fn on_action(&mut self, action: ExploreAction, cx: &mut Context<Self>) {
        match action {
            ExploreAction::OpenTab(index) => {
                self.segmented_drag = None;
                cx.notify();
                let section = if index == 0 {
                    ExploreSection::Plugins
                } else {
                    ExploreSection::Skills
                };
                self.open_section(section, cx);
            }
            ExploreAction::DragTab(drag) => {
                self.segmented_drag = Some(drag);
                cx.notify();
            }
            ExploreAction::CancelTabDrag => {
                self.segmented_drag = None;
                cx.notify();
            }
            ExploreAction::SelectEntry(index) => {
                if let Some(id) = self.entry_id_at(index) {
                    self.select_entry(id, cx);
                }
            }
            ExploreAction::Back => self.close_detail(cx),
        }
    }

    fn on_search_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        if event.keystroke.key.eq_ignore_ascii_case("escape") {
            if !self.query.is_empty() {
                self.query.clear();
                cx.notify();
            }
            return;
        }

        if crate::module::edit_query(&mut self.query, event) {
            cx.notify();
        }
    }
}

impl Render for Screen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::from_appearance(window.appearance());
        let groups = self.groups();
        let selected = self.selected_entry(&groups);
        let view = ExploreView {
            section: self.section,
            query: &self.query,
            search_focus: &self.search_focus,
            groups: &groups,
            selected,
            segmented_drag: self.segmented_drag,
        };
        let this = cx.weak_entity();
        let on_action = move |action: ExploreAction, _window: &mut Window, cx: &mut gpui::App| {
            let _ = this.update(cx, |this, cx| this.on_action(action, cx));
        };
        let on_search_key = cx.listener(|this, event: &KeyDownEvent, _, cx| {
            this.on_search_key(event, cx);
        });
        let on_search_click = cx.listener(|this, _: &ClickEvent, window, cx| {
            window.focus(&this.search_focus, cx);
        });

        view::render(&theme, &view, on_action, on_search_key, on_search_click)
    }
}
