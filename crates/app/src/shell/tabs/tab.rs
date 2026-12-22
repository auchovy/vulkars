// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use std::collections::BTreeMap;

use serde_json::{Map, Value};

use crate::navigation::Route;

// ---------------------------------------------------------------------------
// 标签类型与持久化（对应 `tabs/schema.ts` 与 `tabs/tabs.tsx`）
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionTab {
    pub server: String,
    pub session_id: String,
    pub route_session_id: Option<String>,
    pub route_parent_id: Option<String>,
}

impl SessionTab {
    pub fn new(server: impl Into<String>, session_id: impl Into<String>) -> Self {
        Self {
            server: server.into(),
            session_id: session_id.into(),
            route_session_id: None,
            route_parent_id: None,
        }
    }

    /// 对应 `withRoute`：路由等于会话本身时丢弃路由，没有路由时丢弃父会话。
    pub fn normalized(&self) -> Self {
        let route = self
            .route_session_id
            .as_deref()
            .filter(|route| !route.is_empty() && *route != self.session_id);
        let Some(route) = route else {
            return Self {
                server: self.server.clone(),
                session_id: self.session_id.clone(),
                route_session_id: None,
                route_parent_id: None,
            };
        };
        Self {
            server: self.server.clone(),
            session_id: self.session_id.clone(),
            route_session_id: Some(route.to_string()),
            route_parent_id: self
                .route_parent_id
                .as_deref()
                .filter(|parent| !parent.is_empty())
                .map(str::to_string),
        }
    }

    pub fn from_json(value: &Value) -> Option<Self> {
        let object = value.as_object()?;
        if let Some(kind) = object.get("type").and_then(Value::as_str) {
            if kind != "session" {
                return None;
            }
        }
        let server = object.get("server")?.as_str()?.to_string();
        let session_id = object.get("sessionId")?.as_str()?.to_string();
        let route_session_id = object
            .get("routeSessionId")
            .and_then(Value::as_str)
            .map(str::to_string);
        let route_parent_id = object
            .get("routeParentId")
            .and_then(Value::as_str)
            .map(str::to_string);
        Some(
            Self {
                server,
                session_id,
                route_session_id,
                route_parent_id,
            }
            .normalized(),
        )
    }

    pub fn to_json(&self) -> Value {
        let normalized = self.normalized();
        let mut object = Map::new();
        object.insert("type".into(), "session".into());
        object.insert("server".into(), normalized.server.into());
        object.insert("sessionId".into(), normalized.session_id.into());
        if let Some(route) = normalized.route_session_id {
            object.insert("routeSessionId".into(), route.into());
        }
        if let Some(parent) = normalized.route_parent_id {
            object.insert("routeParentId".into(), parent.into());
        }
        Value::Object(object)
    }
}

pub(super) fn same_session_tab(first: &SessionTab, second: &SessionTab) -> bool {
    first.server == second.server && first.session_id == second.session_id
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct McpSelection {
    pub target: String,
    pub states: BTreeMap<String, bool>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DraftTab {
    pub draft_id: String,
    pub server: String,
    pub directory: String,
    pub worktree: Option<String>,
    pub branch: Option<String>,
    pub mcp: Option<McpSelection>,
}

impl DraftTab {
    pub fn new(
        draft_id: impl Into<String>,
        server: impl Into<String>,
        directory: impl Into<String>,
    ) -> Self {
        Self {
            draft_id: draft_id.into(),
            server: server.into(),
            directory: directory.into(),
            worktree: None,
            branch: None,
            mcp: None,
        }
    }

    pub fn from_json(value: &Value) -> Option<Self> {
        let object = value.as_object()?;
        if let Some(kind) = object.get("type").and_then(Value::as_str) {
            if kind != "draft" {
                return None;
            }
        }
        let draft_id = object.get("draftID")?.as_str()?.to_string();
        let server = object.get("server")?.as_str()?.to_string();
        let directory = object.get("directory")?.as_str()?.to_string();
        let worktree = object
            .get("worktree")
            .and_then(Value::as_str)
            .map(str::to_string);
        let branch = object
            .get("branch")
            .and_then(Value::as_str)
            .map(str::to_string);
        let mcp = object
            .get("mcp")
            .and_then(Value::as_object)
            .and_then(|raw| {
                let target = raw.get("target")?.as_str()?.to_string();
                let states = raw
                    .get("states")
                    .and_then(Value::as_object)
                    .map(|states| {
                        states
                            .iter()
                            .filter_map(|(key, value)| {
                                value.as_bool().map(|flag| (key.clone(), flag))
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                Some(McpSelection { target, states })
            });
        Some(Self {
            draft_id,
            server,
            directory,
            worktree,
            branch,
            mcp,
        })
    }

    pub fn to_json(&self) -> Value {
        let mut object = Map::new();
        object.insert("type".into(), "draft".into());
        object.insert("draftID".into(), self.draft_id.clone().into());
        object.insert("server".into(), self.server.clone().into());
        object.insert("directory".into(), self.directory.clone().into());
        if let Some(worktree) = &self.worktree {
            object.insert("worktree".into(), worktree.clone().into());
        }
        if let Some(branch) = &self.branch {
            object.insert("branch".into(), branch.clone().into());
        }
        if let Some(mcp) = &self.mcp {
            let states = mcp
                .states
                .iter()
                .map(|(key, value)| (key.clone(), Value::Bool(*value)))
                .collect::<Map<_, _>>();
            let mut raw = Map::new();
            raw.insert("target".into(), mcp.target.clone().into());
            raw.insert("states".into(), Value::Object(states));
            object.insert("mcp".into(), Value::Object(raw));
        }
        Value::Object(object)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Tab {
    Session(SessionTab),
    Draft(DraftTab),
}

impl Tab {
    pub fn session(server: impl Into<String>, session_id: impl Into<String>) -> Self {
        Self::Session(SessionTab::new(server, session_id))
    }

    pub fn draft(
        draft_id: impl Into<String>,
        server: impl Into<String>,
        directory: impl Into<String>,
    ) -> Self {
        Self::Draft(DraftTab::new(draft_id, server, directory))
    }

    pub fn session_tab(&self) -> Option<&SessionTab> {
        match self {
            Self::Session(tab) => Some(tab),
            Self::Draft(_) => None,
        }
    }

    pub fn draft_tab(&self) -> Option<&DraftTab> {
        match self {
            Self::Session(_) => None,
            Self::Draft(tab) => Some(tab),
        }
    }

    pub fn from_json(value: &Value) -> Option<Self> {
        match value.get("type").and_then(Value::as_str)? {
            "session" => SessionTab::from_json(value).map(Self::Session),
            "draft" => DraftTab::from_json(value).map(Self::Draft),
            _ => None,
        }
    }

    pub fn to_json(&self) -> Value {
        match self {
            Self::Session(tab) => tab.to_json(),
            Self::Draft(tab) => tab.to_json(),
        }
    }

    pub fn key(&self) -> String {
        tab_key(self)
    }

    pub fn href(&self) -> String {
        tab_href(self)
    }
}

fn base64url_encode(value: &str) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let bytes = value.as_bytes();
    let mut encoded = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let first = chunk[0] as u32;
        let second = chunk.get(1).copied().unwrap_or(0) as u32;
        let third = chunk.get(2).copied().unwrap_or(0) as u32;
        let triple = (first << 16) | (second << 8) | third;
        encoded.push(ALPHABET[((triple >> 18) & 0x3f) as usize] as char);
        encoded.push(ALPHABET[((triple >> 12) & 0x3f) as usize] as char);
        if chunk.len() > 1 {
            encoded.push(ALPHABET[((triple >> 6) & 0x3f) as usize] as char);
        }
        if chunk.len() > 2 {
            encoded.push(ALPHABET[(triple & 0x3f) as usize] as char);
        }
    }
    encoded
}

fn encode_uri_component(value: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut encoded = String::with_capacity(value.len());
    for byte in value.bytes() {
        let unreserved = byte.is_ascii_alphanumeric()
            || matches!(
                byte,
                b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')'
            );
        if unreserved {
            encoded.push(byte as char);
        } else {
            encoded.push('%');
            encoded.push(HEX[(byte >> 4) as usize] as char);
            encoded.push(HEX[(byte & 0x0f) as usize] as char);
        }
    }
    encoded
}

/// 会话路由，对应 `routes/session.ts` 的 `sessionHref`。
pub fn session_href(server: &str, session_id: &str) -> String {
    format!("/server/{}/session/{session_id}", base64url_encode(server))
}

/// 草稿路由，对应 `tabs/tabs.tsx` 的 `draftHref`。
pub fn draft_href(draft_id: &str) -> String {
    format!("/new-session?draftId={}", encode_uri_component(draft_id))
}

/// 标签要跳转的地址；会话标签优先跳到子会话路由。
pub fn tab_href(tab: &Tab) -> String {
    match tab {
        Tab::Draft(draft) => draft_href(&draft.draft_id),
        Tab::Session(tab) => {
            let session_id = tab.route_session_id.as_deref().unwrap_or(&tab.session_id);
            session_href(&tab.server, session_id)
        }
    }
}

/// 标签在持久化和激活态比较里的唯一键；会话标签不受子路由影响。
pub fn tab_key(tab: &Tab) -> String {
    match tab {
        Tab::Draft(draft) => format!("draft:{}", draft.draft_id),
        Tab::Session(tab) => format!(
            "{}\n{}",
            tab.server,
            session_href(&tab.server, &tab.session_id)
        ),
    }
}

pub fn tab_matches_route(tab: &Tab, route: &Route) -> bool {
    match (tab, route) {
        (Tab::Draft(tab), Route::NewSession { draft_id: Some(id) }) => &tab.draft_id == id,
        (Tab::Session(tab), Route::Session { server, session_id }) => {
            &tab.server == server
                && (&tab.session_id == session_id
                    || tab.route_session_id.as_deref() == Some(session_id.as_str()))
        }
        _ => false,
    }
}

pub fn find_session_tab<'a>(
    tabs: &'a [Tab],
    server: &str,
    session_id: &str,
) -> Option<&'a SessionTab> {
    tabs.iter().find_map(|tab| {
        let Tab::Session(tab) = tab else {
            return None;
        };
        (tab.server == server
            && (tab.session_id == session_id
                || tab.route_session_id.as_deref() == Some(session_id)))
        .then_some(tab)
    })
}

pub fn session_id_has_open_tab(tabs: &[Tab], server: &str, session_id: &str) -> bool {
    find_session_tab(tabs, server, session_id).is_some()
}

pub fn session_has_open_tab(tabs: &[Tab], server: &str, session_id: &str) -> bool {
    session_id_has_open_tab(tabs, server, session_id)
}

/// 同一位置最新的草稿标签，对应 `findDraftTab`。
pub fn find_draft_tab<'a>(tabs: &'a [Tab], server: &str, directory: &str) -> Option<&'a DraftTab> {
    tabs.iter().rev().find_map(|tab| match tab {
        Tab::Draft(draft) if draft.server == server && draft.directory == directory => Some(draft),
        _ => None,
    })
}

/// 会话标签的持久化键，对应 `tabKey({ type: "session", ... })`。
pub fn session_tab_key(tab: &SessionTab) -> String {
    tab_key(&Tab::Session(tab.clone()))
}
