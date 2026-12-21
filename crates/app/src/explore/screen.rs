// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 探索页屏幕：市场浏览、搜索与详情（对应 `packages/app/src/explore/market.tsx`、`plugins.tsx`、`skills.tsx`）。

use gpui::{
    ClickEvent, Context, Entity, FocusHandle, IntoElement, KeyDownEvent, Render, Window,
};

use ui::explore::{
    CatalogPluginDetailView, CatalogSkillDetailView, DetailContentView, DetailView, EntryView,
    ExploreAction, ExploreView, GroupView, HeaderView, MarketView, PluginDetailView, SectionView,
    SkillDetailView, TabView,
};
use ui::theme::Theme;

use crate::navigation::{Navigation, Route};

use super::catalog::{
    CatalogPlugin, CatalogSkill, ExploreItem, ExploreSection, InstalledSkill, MarketEntry,
    MarketGroup, PluginInfo, PluginState, category_label, explore_groups,
};

pub struct Screen {
    navigation: Entity<Navigation>,
    section: ExploreSection,
    query: String,
    selected_id: Option<String>,
    search_focus: FocusHandle,
    installed_plugins: Vec<PluginInfo>,
    installed_skills: Vec<InstalledSkill>,
    catalog_plugins: Vec<CatalogPlugin>,
    catalog_skills: Vec<CatalogSkill>,
}

impl Screen {
    pub fn new(cx: &mut Context<Self>, navigation: Entity<Navigation>) -> Self {
        let (section, selected_id) = match navigation.read(cx).route() {
            Route::Explore { section, id } => (
                ExploreSection::from_route(section.as_deref()),
                id.clone(),
            ),
            _ => (ExploreSection::Plugins, None),
        };

        let screen = Self {
            navigation,
            section,
            query: String::new(),
            selected_id,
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
                let section = if index == 0 {
                    ExploreSection::Plugins
                } else {
                    ExploreSection::Skills
                };
                self.open_section(section, cx);
            }
            ExploreAction::SelectEntry(index) => {
                if let Some(id) = self.entry_id_at(index) {
                    self.select_entry(id, cx);
                }
            }
        }
    }

    fn on_search_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let key = event.keystroke.key.to_lowercase();

        if key == "backspace" {
            if self.query.pop().is_some() {
                cx.notify();
            }
            return;
        }

        if key == "escape" {
            if !self.query.is_empty() {
                self.query.clear();
                cx.notify();
            }
            return;
        }

        if let Some(ch) = event.keystroke.key_char.as_deref() {
            if !ch.is_empty() && !ch.chars().any(|c| c.is_control()) {
                self.query.push_str(ch);
                cx.notify();
            }
        }
    }
}

impl Render for Screen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::from_appearance(window.appearance());
        let groups = self.groups();
        let selected = self.selected_entry(&groups);
        let selected_id = self.selected_id.as_deref();
        let query = self.query.as_str();
        let tabs = [
            TabView {
                id: "explore-tab-plugins",
                label: ExploreSection::Plugins.label(),
                active: self.section == ExploreSection::Plugins,
            },
            TabView {
                id: "explore-tab-skills",
                label: ExploreSection::Skills.label(),
                active: self.section == ExploreSection::Skills,
            },
        ];
        let view = ExploreView {
            header: HeaderView {
                description: self.section.description(),
                tabs: &tabs,
                query,
                focus: &self.search_focus,
            },
            market: market_view(&groups, selected_id, query),
            detail: selected.map(detail_view),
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

        ui::explore::render(&theme, &view, on_action, on_search_key, on_search_click)
    }
}

fn market_view<'a>(
    groups: &'a [MarketGroup],
    selected_id: Option<&str>,
    query: &'a str,
) -> MarketView<'a> {
    let mut action = 0usize;
    let views = groups
        .iter()
        .map(|group| GroupView {
            title: &group.title,
            sections: group
                .sections
                .iter()
                .map(|section| SectionView {
                    title: &section.title,
                    entries: section
                        .entries
                        .iter()
                        .map(|entry| {
                            let view = EntryView {
                                key: &entry.key,
                                name: &entry.name,
                                description: &entry.description,
                                source_label: &entry.source_label,
                                badge: entry.badge.as_deref(),
                                tone: entry.tone,
                                selected: selected_id == Some(entry.id.as_str()),
                                action,
                            };
                            action += 1;
                            view
                        })
                        .collect(),
                })
                .collect(),
        })
        .collect();

    MarketView {
        groups: views,
        query,
    }
}

fn detail_view(entry: &MarketEntry) -> DetailView<'_> {
    DetailView {
        name: &entry.name,
        tone: entry.tone,
        source_label: &entry.source_label,
        description: &entry.description,
        failed: entry.failed,
        badge: entry.badge.as_deref(),
        installable: entry.install_label.is_some(),
        content: detail_content(&entry.item),
    }
}

fn detail_content(item: &ExploreItem) -> DetailContentView<'_> {
    match item {
        ExploreItem::Plugin(plugin) => {
            let failed_error = match &plugin.state {
                PluginState::Failed { error, .. } => Some(error.as_str()),
                _ => None,
            };
            let (author, repository, tools, skills) = match &plugin.display {
                Some(display) => (
                    display
                        .author
                        .as_deref()
                        .filter(|author| !author.is_empty()),
                    display
                        .repository
                        .as_deref()
                        .filter(|repository| !repository.is_empty()),
                    display
                        .tools
                        .as_deref()
                        .filter(|tools| !tools.is_empty())
                        .map(|tools| tools.iter().map(String::as_str).collect())
                        .unwrap_or_default(),
                    display
                        .skills
                        .as_deref()
                        .filter(|skills| !skills.is_empty())
                        .map(|skills| skills.iter().map(|skill| skill.name.as_str()).collect())
                        .unwrap_or_default(),
                ),
                None => (None, None, Vec::new(), Vec::new()),
            };

            DetailContentView::Plugin(PluginDetailView {
                failed_error,
                author,
                repository,
                tools,
                skills,
            })
        }
        ExploreItem::Skill(skill) => DetailContentView::Skill(SkillDetailView {
            path: &skill.path,
            autoinvoke: skill.autoinvoke,
            content: &skill.content,
        }),
        ExploreItem::CatalogPlugin(entry) => {
            DetailContentView::CatalogPlugin(CatalogPluginDetailView {
                author: &entry.author,
                package: &entry.package,
                details: entry.details.as_deref(),
                tools: entry.tools.iter().map(String::as_str).collect(),
                mcp_servers: entry.mcp_servers.iter().map(String::as_str).collect(),
                skills: entry
                    .skills
                    .iter()
                    .map(|skill| skill.name.as_str())
                    .collect(),
                version: entry.version.as_deref(),
            })
        }
        ExploreItem::CatalogSkill(entry) => {
            DetailContentView::CatalogSkill(CatalogSkillDetailView {
                category: entry.category.map(category_label),
                title: &entry.title,
                description: &entry.description,
                instructions: &entry.instructions,
            })
        }
    }
}
