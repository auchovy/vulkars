// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 右侧侧面板（对应 Electron `side-region.tsx` 与 `panels.tsx` 的新标签页模型）。
//!
//! 面板打开且没有标签时自动加入一个“新标签页”；标签栏末尾的加号可继续新建，
//! 关闭最后一个标签会收起面板。视觉组件位于 [`crate::shell::view::side_panel`]。

use gpui::{Context, Render, Window, prelude::*};

use crate::shell::view::side_panel::{SidePanelAction, SidePanelTab, SidePanelView};
use theme::Theme;

/// 标签页占位标签：当前 demo 只开“新标签页”，不携带业务数据。
const NEW_TAB: SidePanelTab<'static> = SidePanelTab {
    label: "新标签页",
    icon: None,
    closable: true,
};

/// 一个“新标签页”标签；id 用于关闭后挑选相邻标签保持选中。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct NewTab {
    id: u64,
}

/// 侧面板实体：维护新标签页列表与当前选中标签。
pub struct SidePanel {
    tabs: Vec<NewTab>,
    active: Option<u64>,
    next_id: u64,
    /// 用户点击面板开关按钮后置位，由根视图观察并切换侧面板。
    toggle_requested: bool,
    /// 关闭最后一个标签后置位，由根视图观察并收起侧面板。
    close_requested: bool,
}

impl SidePanel {
    pub fn new() -> Self {
        Self {
            tabs: Vec::new(),
            active: None,
            next_id: 1,
            toggle_requested: false,
            close_requested: false,
        }
    }

    /// 面板打开且没有标签时补一个“新标签页”，对应 Electron 每次打开空侧区
    /// 自动开一个新标签。
    pub fn ensure_new_tab(&mut self, cx: &mut Context<Self>) {
        if self.tabs.is_empty() {
            self.open_new_tab(cx);
        }
    }

    pub fn take_toggle_requested(&mut self) -> bool {
        std::mem::take(&mut self.toggle_requested)
    }

    pub fn take_close_requested(&mut self) -> bool {
        std::mem::take(&mut self.close_requested)
    }

    fn open_new_tab(&mut self, cx: &mut Context<Self>) {
        let id = self.next_id;
        self.next_id += 1;
        self.tabs.push(NewTab { id });
        self.active = Some(id);
        cx.notify();
    }

    fn select_tab(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.get(index) else {
            return;
        };
        if self.active == Some(tab.id) {
            return;
        }
        self.active = Some(tab.id);
        cx.notify();
    }

    fn close_tab(&mut self, index: usize, cx: &mut Context<Self>) {
        if index >= self.tabs.len() {
            return;
        }
        let closing = self.tabs[index].id;
        self.tabs.remove(index);
        if self.tabs.is_empty() {
            self.active = None;
            self.close_requested = true;
        } else if self.active == Some(closing) {
            // 与 Electron 一致：关闭当前标签后选后一个，没有则选前一个。
            let next = index.min(self.tabs.len() - 1);
            self.active = Some(self.tabs[next].id);
        }
        cx.notify();
    }

    fn apply_action(&mut self, action: SidePanelAction, cx: &mut Context<Self>) {
        match action {
            SidePanelAction::SelectTab(index) => self.select_tab(index, cx),
            SidePanelAction::CloseTab(index) => self.close_tab(index, cx),
            SidePanelAction::NewTab => self.open_new_tab(cx),
            SidePanelAction::TogglePanel => {
                self.toggle_requested = true;
                cx.notify();
            }
        }
    }

    fn active_index(&self) -> Option<usize> {
        let active = self.active?;
        self.tabs.iter().position(|tab| tab.id == active)
    }
}

impl Default for SidePanel {
    fn default() -> Self {
        Self::new()
    }
}

impl Render for SidePanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::from_appearance(window.appearance());
        let tabs = vec![NEW_TAB; self.tabs.len()];
        let view = SidePanelView {
            tabs: &tabs,
            active_tab: self.active_index(),
            show_new_tab: true,
        };
        let this = cx.weak_entity();
        crate::shell::view::side_panel::render(&theme, &view, move |action, _window, cx| {
            let _ = this.update(cx, |this, cx| this.apply_action(action, cx));
        })
    }
}
