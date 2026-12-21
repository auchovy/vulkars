// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use std::collections::BTreeSet;

use super::tab::{same_session_tab, SessionTab, Tab};

pub const CLOSED_TAB_LIMIT: usize = 100;

// ---------------------------------------------------------------------------
// 最近关闭标签页栈（对应 `tabs/closed.ts`）
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct TabInfo {
    pub title: Option<String>,
    pub directory: Option<String>,
    pub prompted: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClosedTab {
    pub tab: SessionTab,
    pub index: usize,
    pub info: Option<TabInfo>,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct TakenClosedTab {
    pub entry: Option<ClosedTab>,
    pub stack: Vec<ClosedTab>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NextTab<'a> {
    /// 关闭的不是当前标签，路由保持不动。
    Stay,
    Select(&'a Tab),
    /// 关闭后没有剩余标签，回到首页。
    Clear,
}

fn is_open(tabs: &[Tab], target: &SessionTab) -> bool {
    tabs.iter().any(|tab| {
        tab.session_tab()
            .is_some_and(|session| same_session_tab(session, target))
    })
}

/// 记录一个关闭的会话标签；草稿标签关闭即删除，不进入栈。
pub fn push_closed_tab(
    stack: &[ClosedTab],
    tab: &Tab,
    index: usize,
    info: Option<TabInfo>,
) -> Vec<ClosedTab> {
    let Some(session) = tab.session_tab() else {
        return stack.to_vec();
    };
    let mut next: Vec<ClosedTab> = stack
        .iter()
        .filter(|entry| !same_session_tab(&entry.tab, session))
        .cloned()
        .collect();
    next.push(ClosedTab {
        tab: session.clone(),
        index,
        info,
    });
    if next.len() > CLOSED_TAB_LIMIT {
        let excess = next.len() - CLOSED_TAB_LIMIT;
        next.drain(..excess);
    }
    next
}

/// 最近关闭且当前没打开的标签，按最近优先。
pub fn list_closed_tabs<'a>(stack: &'a [ClosedTab], tabs: &[Tab]) -> Vec<&'a ClosedTab> {
    let mut seen = BTreeSet::new();
    stack
        .iter()
        .rev()
        .filter(|entry| {
            let key = (entry.tab.server.as_str(), entry.tab.session_id.as_str());
            if !seen.insert(key) {
                return false;
            }
            !is_open(tabs, &entry.tab)
        })
        .collect()
}

/// 取出一个最近关闭的标签；没有目标时跳过已重新打开的旧条目。
pub fn take_closed_tab(
    stack: &[ClosedTab],
    tabs: &[Tab],
    target: Option<&SessionTab>,
) -> TakenClosedTab {
    if let Some(target) = target {
        let Some(index) = stack
            .iter()
            .rposition(|entry| same_session_tab(&entry.tab, target))
        else {
            return TakenClosedTab {
                entry: None,
                stack: stack.to_vec(),
            };
        };
        let entry = &stack[index];
        if is_open(tabs, &entry.tab) {
            return TakenClosedTab {
                entry: None,
                stack: stack.to_vec(),
            };
        }
        let mut remaining = stack.to_vec();
        remaining.remove(index);
        return TakenClosedTab {
            entry: Some(entry.clone()),
            stack: remaining,
        };
    }

    let mut remaining = stack.to_vec();
    while let Some(entry) = remaining.pop() {
        if !is_open(tabs, &entry.tab) {
            return TakenClosedTab {
                entry: Some(entry),
                stack: remaining,
            };
        }
    }
    TakenClosedTab {
        entry: None,
        stack: remaining,
    }
}

pub fn remove_closed_tabs(stack: &[ClosedTab], server: &str, session_ids: &[String]) -> Vec<ClosedTab> {
    let removed: BTreeSet<&str> = session_ids.iter().map(String::as_str).collect();
    stack
        .iter()
        .filter(|entry| {
            entry.tab.server != server || !removed.contains(entry.tab.session_id.as_str())
        })
        .cloned()
        .collect()
}

/// 关闭 `index` 处标签后应跳转的相邻标签。
pub fn next_tab_after_close<'a>(
    tabs: &'a [Tab],
    index: usize,
    active: bool,
) -> NextTab<'a> {
    if !active {
        return NextTab::Stay;
    }
    if let Some(tab) = tabs.get(index + 1) {
        return NextTab::Select(tab);
    }
    if index > 0 {
        if let Some(tab) = tabs.get(index - 1) {
            return NextTab::Select(tab);
        }
    }
    NextTab::Clear
}
