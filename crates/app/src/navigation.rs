// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 应用级路由与导航状态（对应 Electron `packages/app/src/shell/state/layout.tsx`
//! 的 `LayoutRoute` 与 `shell/routes/routes.tsx`）。
//!
//! 所有屏幕模块共享这份最小契约：屏幕只读当前路由、通过
//! [`Navigation::navigate`] 请求跳转，壳层（标题栏、侧栏、标签）据此同步选中态。

use gpui::Context;

/// 设置页的分区，对应 `packages/app/src/settings/route.ts`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsPage {
    General,
    Appearance,
    Keybinds,
    Permissions,
    Workspaces,
    Experimental,
    Notifications,
    Memory,
    Models,
    Providers,
    Servers,
    Trash,
    About,
}

/// 应用级路由。字段命名与 Electron 的 URL 路由保持可逆映射。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Route {
    NewSession {
        draft_id: Option<String>,
    },
    Session {
        server: String,
        session_id: String,
    },
    Settings {
        page: Option<SettingsPage>,
    },
    Explore {
        section: Option<String>,
        id: Option<String>,
    },
    Knowledge,
    Scheduled,
    Inbox,
    Connect {
        url: Option<String>,
    },
    Components,
    Plugin {
        plugin: String,
        surface: String,
    },
}

/// 导航历史与当前路由。以 GPUI 实体形式挂在窗口根视图上，观察者随其刷新。
pub struct Navigation {
    route: Route,
    history: Vec<Route>,
    cursor: usize,
}

impl Navigation {
    pub fn new() -> Self {
        let route = Route::NewSession { draft_id: None };
        Self {
            history: vec![route.clone()],
            route,
            cursor: 0,
        }
    }

    pub fn route(&self) -> &Route {
        &self.route
    }

    pub fn can_go_back(&self) -> bool {
        self.cursor > 0
    }

    pub fn can_go_forward(&self) -> bool {
        self.cursor + 1 < self.history.len()
    }

    /// 跳到同一路由时不产生新历史；否则截断前进历史再追加。
    pub fn navigate(&mut self, route: Route, cx: &mut Context<Self>) {
        if route == self.route {
            return;
        }
        self.history.truncate(self.cursor + 1);
        self.history.push(route.clone());
        self.cursor = self.history.len() - 1;
        self.route = route;
        cx.notify();
    }

    pub fn back(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.can_go_back() {
            return false;
        }
        self.cursor -= 1;
        self.route = self.history[self.cursor].clone();
        cx.notify();
        true
    }

    pub fn forward(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.can_go_forward() {
            return false;
        }
        self.cursor += 1;
        self.route = self.history[self.cursor].clone();
        cx.notify();
        true
    }
}

impl Default for Navigation {
    fn default() -> Self {
        Self::new()
    }
}
