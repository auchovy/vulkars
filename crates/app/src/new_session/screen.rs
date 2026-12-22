// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 新建会话首页屏幕实体。
//!
//! 只保留欢迎语与项目选择；输入区统一复用 [`crate::composer::Screen`]，
//! 由首页垂直居中呈现，提交逻辑由根视图驱动层处理。

use gpui::{App, Context, Entity, IntoElement, Render, Subscription, Window};

use crate::new_session::view::{MenuRowView, MenuView, ScreenAction, ScreenView, TriggerView};
use theme::Theme;

use crate::composer;
use crate::navigation::{Navigation, Route};

const SUBTITLE: &str = "在任意项目里开始一段对话，或直接描述你想构建的东西。";

/// 可选择的工作目录。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectOption {
    pub name: String,
    pub directory: String,
}

/// 新建会话首页屏幕实体。
pub struct Screen {
    _navigation_sub: Subscription,
    composer: Entity<composer::Screen>,
    projects: Vec<ProjectOption>,
    selected_project: Option<String>,
    project_menu_open: bool,
}

impl Screen {
    pub fn new(
        cx: &mut Context<Self>,
        navigation: Entity<Navigation>,
        composer: Entity<composer::Screen>,
    ) -> Self {
        let navigation_sub = cx.observe(&navigation, |screen, navigation, cx| {
            if matches!(
                navigation.read(cx).route(),
                Route::Home | Route::NewSession { .. }
            ) {
                screen.project_menu_open = false;
            }
            cx.notify();
        });
        Self {
            _navigation_sub: navigation_sub,
            composer,
            projects: Vec::new(),
            selected_project: None,
            project_menu_open: false,
        }
    }

    pub fn set_projects(&mut self, projects: Vec<ProjectOption>, cx: &mut Context<Self>) {
        self.projects = projects;
        let valid = self.selected_project.as_deref().is_some_and(|directory| {
            self.projects
                .iter()
                .any(|project| project.directory == directory)
        });
        if !valid {
            self.selected_project = self
                .projects
                .first()
                .map(|project| project.directory.clone());
        }
        cx.notify();
    }

    pub fn selected_project(&self) -> Option<&ProjectOption> {
        let directory = self.selected_project.as_deref()?;
        self.projects
            .iter()
            .find(|project| project.directory == directory)
    }

    /// 选择指定目录对应的项目；目录不在候选中时保持原选择。
    pub fn set_selected_project(&mut self, directory: Option<&str>, cx: &mut Context<Self>) {
        let Some(directory) = directory else {
            return;
        };
        if !self
            .projects
            .iter()
            .any(|project| project.directory == directory)
        {
            return;
        }
        if self.selected_project.as_deref() == Some(directory) {
            return;
        }
        self.selected_project = Some(directory.to_string());
        cx.notify();
    }

    fn handle_action(&mut self, action: ScreenAction, cx: &mut Context<Self>) {
        match action {
            ScreenAction::ToggleProject => {
                self.project_menu_open = !self.project_menu_open;
            }
            ScreenAction::ChooseProject(index) => {
                if let Some(project) = self.projects.get(index) {
                    self.selected_project = Some(project.directory.clone());
                }
                self.project_menu_open = false;
            }
        }
        cx.notify();
    }
}

impl Render for Screen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::from_appearance(window.appearance());
        let project_label = self
            .selected_project()
            .map(|project| project.name.clone())
            .unwrap_or_else(|| "选择项目".to_owned());
        let project_rows: Vec<MenuRowView<'_>> = self
            .projects
            .iter()
            .map(|project| MenuRowView {
                label: &project.name,
                selected: self.selected_project.as_deref() == Some(project.directory.as_str()),
                disabled: false,
            })
            .collect();
        let project_menu = self.project_menu_open.then(|| MenuView {
            rows: &project_rows,
            empty_label: "没有可选择的项目",
        });

        let view = ScreenView {
            subtitle: SUBTITLE,
            project: TriggerView {
                label: &project_label,
                open: self.project_menu_open,
            },
            project_menu,
        };

        let weak = cx.weak_entity();
        let on_action = move |action: ScreenAction, _window: &mut Window, cx: &mut App| {
            let _ = weak.update(cx, |screen, cx| screen.handle_action(action, cx));
        };
        crate::new_session::view::render(
            &theme,
            &view,
            self.composer.clone().into_any_element(),
            on_action,
        )
    }
}
