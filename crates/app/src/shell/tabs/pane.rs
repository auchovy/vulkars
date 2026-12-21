// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SessionPane {
    Side,
    Split,
    Bottom,
}

impl SessionPane {
    pub const ALL: [Self; 3] = [Self::Side, Self::Split, Self::Bottom];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Side => "side",
            Self::Split => "split",
            Self::Bottom => "bottom",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "side" => Some(Self::Side),
            "split" => Some(Self::Split),
            "bottom" => Some(Self::Bottom),
            _ => None,
        }
    }
}

/// 一个会话内的标签条状态，对应 `SessionTabs`。
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct SessionTabs {
    pub all: Vec<String>,
    pub active: Option<String>,
    /// 只记录不在侧栏分区的标签。
    pub panes: Option<BTreeMap<String, SessionPane>>,
    pub selected: Option<BTreeMap<SessionPane, String>>,
}

/// 标签条加当前预览标签，对应 `SessionTabState`。
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct SessionTabState {
    pub tabs: SessionTabs,
    pub preview: Option<String>,
}

pub fn session_tab_pane(tabs: &SessionTabs, tab: &str) -> SessionPane {
    tabs.panes
        .as_ref()
        .and_then(|panes| panes.get(tab))
        .copied()
        .unwrap_or(SessionPane::Side)
}

fn pane_tabs<'a>(tabs: &'a SessionTabs, pane: SessionPane) -> Vec<&'a str> {
    tabs.all
        .iter()
        .map(String::as_str)
        .filter(|tab| session_tab_pane(tabs, tab) == pane)
        .collect()
}

/// 某个分区当前显示的标签：激活标签所在分区直接显示它，否则用分区自己的选中项。
pub fn session_pane_tab(tabs: &SessionTabs, pane: SessionPane) -> Option<&str> {
    if let Some(active) = tabs.active.as_deref() {
        if session_tab_pane(tabs, active) == pane {
            return Some(active);
        }
    }
    tabs.selected
        .as_ref()
        .and_then(|selected| selected.get(&pane))
        .map(String::as_str)
}

/// 把上一次的分区归属带入刚写入的标签条，对应 `placeSessionTabs`。
/// 新标签优先去 `target`，其次接替被替换标签的位置，再按同插件末尾标签归属，
/// 最后回落到侧栏分区。
pub fn place_session_tabs(
    previous: &SessionTabs,
    next: &SessionTabs,
    target: Option<SessionPane>,
) -> SessionTabs {
    let kept: BTreeSet<&str> = previous.all.iter().map(String::as_str).collect();
    let placement = if next.panes.is_some() {
        next
    } else {
        previous
    };

    let placed = |tab: &str, index: usize| -> SessionPane {
        if kept.contains(tab) {
            return session_tab_pane(placement, tab);
        }
        if let Some(target) = target {
            return target;
        }
        if let Some(replaced) = previous.all.get(index) {
            if !next.all.iter().any(|item| item == replaced) {
                return session_tab_pane(previous, replaced);
            }
        }
        if let Some(colon) = tab.find(':') {
            let plugin = &tab[..=colon];
            if let Some(sibling) = previous
                .all
                .iter()
                .rev()
                .find(|item| item.starts_with(plugin))
            {
                return session_tab_pane(previous, sibling);
            }
        }
        SessionPane::Side
    };

    let panes: BTreeMap<String, SessionPane> = next
        .all
        .iter()
        .enumerate()
        .filter_map(|(index, tab)| {
            let pane = placed(tab, index);
            (pane != SessionPane::Side).then(|| (tab.clone(), pane))
        })
        .collect();
    let placed_tabs = SessionTabs {
        all: next.all.clone(),
        active: next.active.clone(),
        panes: (!panes.is_empty()).then(|| panes.clone()),
        selected: None,
    };
    let active_pane = next
        .active
        .as_deref()
        .map(|active| session_tab_pane(&placed_tabs, active));
    let mut selected = BTreeMap::new();

    for pane in SessionPane::ALL {
        if Some(pane) == active_pane {
            if let Some(active) = &next.active {
                selected.insert(pane, active.clone());
            }
            continue;
        }
        let members = pane_tabs(&placed_tabs, pane);
        let Some(shown) = session_pane_tab(previous, pane) else {
            if pane != SessionPane::Side {
                if let Some(first) = members.first() {
                    selected.insert(pane, (*first).to_string());
                }
            }
            continue;
        };
        if members.iter().any(|member| *member == shown)
            || (pane == SessionPane::Side
                && !kept.contains(shown)
                && !next.all.iter().any(|tab| tab == shown))
        {
            selected.insert(pane, shown.to_string());
            continue;
        }
        let before = pane_tabs(previous, pane);
        let index = before.iter().position(|tab| *tab == shown);
        let neighbour = index.and_then(|index| {
            let mut candidates: Vec<&str> = before[..index].iter().rev().copied().collect();
            candidates.extend(before.iter().skip(index + 1).copied());
            candidates
                .into_iter()
                .find(|tab| members.iter().any(|member| member == tab))
        });
        let fallback = neighbour.or_else(|| members.first().copied());
        if let Some(fallback) = fallback {
            selected.insert(pane, fallback.to_string());
        }
    }

    SessionTabs {
        all: next.all.clone(),
        active: next.active.clone(),
        panes: (!panes.is_empty()).then_some(panes),
        selected: (!selected.is_empty()).then_some(selected),
    }
}

/// 把标签移入指定分区并选中，对应 `moveSessionTab`。
pub fn move_session_tab(
    current: &SessionTabs,
    tab: &str,
    pane: SessionPane,
    before: Option<&str>,
) -> SessionTabs {
    let rest: Vec<String> = current
        .all
        .iter()
        .filter(|item| item.as_str() != tab)
        .cloned()
        .collect();
    let members: Vec<String> = rest
        .iter()
        .filter(|item| session_tab_pane(current, item) == pane)
        .cloned()
        .collect();
    let anchor = before.and_then(|before| {
        if members.iter().any(|member| member == before) {
            Some(before.to_string())
        } else {
            members.first().cloned()
        }
    });
    let last = members.last().cloned();
    let position = if let Some(anchor) = anchor {
        rest.iter()
            .position(|item| item == &anchor)
            .unwrap_or(rest.len())
    } else if let Some(last) = last {
        rest.iter()
            .position(|item| item == &last)
            .map(|index| index + 1)
            .unwrap_or(rest.len())
    } else {
        rest.len()
    };

    let mut panes = current.panes.clone().unwrap_or_default();
    panes.remove(tab);
    if pane != SessionPane::Side {
        panes.insert(tab.to_string(), pane);
    }

    let mut all = Vec::with_capacity(rest.len() + 1);
    all.extend_from_slice(&rest[..position]);
    all.push(tab.to_string());
    all.extend_from_slice(&rest[position..]);

    place_session_tabs(
        current,
        &SessionTabs {
            all,
            active: Some(tab.to_string()),
            panes: Some(panes),
            selected: None,
        },
        None,
    )
}

fn session_tab_preview(
    current: &SessionTabState,
    launchers: Option<&BTreeSet<String>>,
) -> Option<String> {
    if let Some(active) = &current.tabs.active {
        if launchers.is_some_and(|set| set.contains(active)) {
            return Some(active.clone());
        }
    }
    current.preview.clone().or_else(|| {
        launchers.and_then(|set| {
            current
                .tabs
                .all
                .iter()
                .find(|tab| set.contains(*tab))
                .cloned()
        })
    })
}

fn bare_tabs(all: Vec<String>, active: Option<String>) -> SessionTabs {
    SessionTabs {
        all,
        active,
        panes: None,
        selected: None,
    }
}

/// 预览某个标签：用新标签替换当前预览标签，对应 `previewSessionTab`。
pub fn preview_session_tab(current: &SessionTabState, tab: &str) -> SessionTabState {
    preview_session_tab_with_launchers(current, tab, &BTreeSet::new())
}

pub fn preview_session_tab_with_launchers(
    current: &SessionTabState,
    tab: &str,
    launchers: &BTreeSet<String>,
) -> SessionTabState {
    preview_session_tab_inner(current, tab, Some(launchers))
}

fn preview_session_tab_inner(
    current: &SessionTabState,
    tab: &str,
    launchers: Option<&BTreeSet<String>>,
) -> SessionTabState {
    let preview = session_tab_preview(current, launchers);
    let preview_index = preview
        .as_deref()
        .and_then(|item| current.tabs.all.iter().position(|tab| tab == item));
    let existing_index = current.tabs.all.iter().position(|item| item == tab);

    if existing_index.is_some() {
        if preview_index.is_none() || preview.as_deref() == Some(tab) {
            let keep_preview = (preview.as_deref() == Some(tab)).then(|| tab.to_string());
            return SessionTabState {
                tabs: bare_tabs(current.tabs.all.clone(), Some(tab.to_string())),
                preview: keep_preview,
            };
        }
        let preview = preview.clone().unwrap_or_default();
        return SessionTabState {
            tabs: bare_tabs(
                current
                    .tabs
                    .all
                    .iter()
                    .filter(|item| item.as_str() != preview)
                    .cloned()
                    .collect(),
                Some(tab.to_string()),
            ),
            preview: None,
        };
    }

    if preview_index.is_none() {
        let mut all = current.tabs.all.clone();
        all.push(tab.to_string());
        return SessionTabState {
            tabs: bare_tabs(all, Some(tab.to_string())),
            preview: Some(tab.to_string()),
        };
    }

    let index = preview_index.unwrap_or_default();
    let all = current
        .tabs
        .all
        .iter()
        .enumerate()
        .map(|(current_index, item)| {
            if current_index == index {
                tab.to_string()
            } else {
                item.clone()
            }
        })
        .collect();
    SessionTabState {
        tabs: bare_tabs(all, Some(tab.to_string())),
        preview: Some(tab.to_string()),
    }
}

/// 打开（固定）标签：`first` 把它放到最前并保留预览标签，对应 `openSessionTab`。
pub fn open_session_tab(current: &SessionTabState, tab: &str, first: bool) -> SessionTabState {
    open_session_tab_with_launchers(current, tab, &BTreeSet::new(), first)
}

pub fn open_session_tab_with_launchers(
    current: &SessionTabState,
    tab: &str,
    launchers: &BTreeSet<String>,
    first: bool,
) -> SessionTabState {
    let preview = session_tab_preview(current, Some(launchers));

    if first {
        let mut all = vec![tab.to_string()];
        all.extend(
            current
                .tabs
                .all
                .iter()
                .filter(|item| item.as_str() != tab)
                .cloned(),
        );
        return SessionTabState {
            tabs: bare_tabs(all, Some(tab.to_string())),
            preview,
        };
    }

    let preview_index = preview
        .as_deref()
        .and_then(|item| current.tabs.all.iter().position(|tab| tab == item));
    let existing_index = current.tabs.all.iter().position(|item| item == tab);

    if existing_index.is_some() {
        if preview_index.is_none() || preview.as_deref() == Some(tab) {
            return SessionTabState {
                tabs: bare_tabs(current.tabs.all.clone(), Some(tab.to_string())),
                preview: None,
            };
        }
        let preview = preview.as_deref().unwrap_or_default();
        return SessionTabState {
            tabs: bare_tabs(
                current
                    .tabs
                    .all
                    .iter()
                    .filter(|item| item.as_str() != preview)
                    .cloned()
                    .collect(),
                Some(tab.to_string()),
            ),
            preview: None,
        };
    }

    if preview_index.is_none() {
        let mut all = current.tabs.all.clone();
        all.push(tab.to_string());
        return SessionTabState {
            tabs: bare_tabs(all, Some(tab.to_string())),
            preview: None,
        };
    }

    let index = preview_index.unwrap_or_default();
    let all = current
        .tabs
        .all
        .iter()
        .enumerate()
        .map(|(current_index, item)| {
            if current_index == index {
                tab.to_string()
            } else {
                item.clone()
            }
        })
        .collect();
    SessionTabState {
        tabs: bare_tabs(all, Some(tab.to_string())),
        preview: None,
    }
}

/// 关闭标签并选出新的激活标签，对应 `closeSessionTab`。
pub fn close_session_tab(current: &SessionTabState, tab: &str) -> SessionTabState {
    let all: Vec<String> = current
        .tabs
        .all
        .iter()
        .filter(|item| item.as_str() != tab)
        .cloned()
        .collect();
    let preview = if current.preview.as_deref() == Some(tab) {
        None
    } else {
        current.preview.clone()
    };

    if current.tabs.active.as_deref() != Some(tab) {
        let mut tabs = current.tabs.clone();
        tabs.all = all;
        return SessionTabState { tabs, preview };
    }

    let pane = session_tab_pane(&current.tabs, tab);
    let members: Vec<String> = pane_tabs(&current.tabs, pane)
        .into_iter()
        .map(str::to_string)
        .collect();
    let index = members.iter().position(|item| item == tab);
    let other: Vec<String> = SessionPane::ALL
        .iter()
        .flat_map(|pane| {
            if *pane == session_tab_pane(&current.tabs, tab) {
                Vec::new()
            } else {
                session_pane_tab(&current.tabs, *pane)
                    .map(str::to_string)
                    .into_iter()
                    .collect()
            }
        })
        .collect();
    let next_active = index
        .and_then(|index| {
            if index > 0 {
                Some(members[index - 1].clone())
            } else {
                members.get(index + 1).cloned()
            }
        })
        .or_else(|| {
            other
                .into_iter()
                .find(|item| all.iter().any(|tab| tab == item))
        })
        .or_else(|| all.first().cloned());

    let mut tabs = current.tabs.clone();
    tabs.all = all;
    tabs.active = next_active;
    SessionTabState { tabs, preview }
}
