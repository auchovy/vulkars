// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::runtime::persistence::{SERVER_KEY, SERVER_KEY_V3};

use super::connection::{
    normalize_server_url, resolve_server_list, resolve_visible_servers,
    ServerConnection,
};
use super::key::ServerKey;

/// 旧版构建保留的目录记录，迁移后删除。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredProject {
    /// 工作区目录。
    pub worktree: String,
}

/// 服务器列表持久化状态，对应 TS `ServerState`。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ServerState {
    /// 持久化的服务器列表。
    pub list: Vec<ServerConnection>,
    /// 每个服务器键是否被隐藏。
    pub hidden: BTreeMap<String, bool>,
    /// 每个作用域最后使用的项目 ID。
    #[serde(rename = "lastProjectID")]
    pub last_project_id: BTreeMap<String, String>,
    /// 每个作用域使用过的项目 ID。
    #[serde(rename = "usedProjectIDs")]
    pub used_project_ids: BTreeMap<String, Vec<String>>,
    /// 每个服务器最后报告的主机名。
    pub hostnames: BTreeMap<String, String>,
    /// 旧版按作用域保存的目录列表，等待迁移消费。
    pub projects: BTreeMap<String, Vec<StoredProject>>,
}

/// 服务器列表的存储与变更入口。
///
/// 存储键为 `server`，迁移来源为 `server.v3`。
pub struct ServerRegistry {
    /// 当前持久化状态。
    pub state: ServerState,
}

impl ServerRegistry {
    /// 存储键，对应 `Persist.global("server")`。
    pub const STORAGE_KEY: &'static str = SERVER_KEY;
    /// 旧版存储键，仅作为迁移来源。
    pub const PREVIOUS_KEY: &'static str = SERVER_KEY_V3;

    /// 创建一个空的服务器注册表。
    pub fn new() -> Self {
        Self {
            state: ServerState::default(),
        }
    }

    /// 由持久化状态恢复。
    pub fn from_state(state: ServerState) -> Self {
        Self { state }
    }

    /// 全部服务器：启动参数与持久化列表合并后的结果。
    pub fn all_servers(
        &self,
        provided: &[ServerConnection],
    ) -> Vec<ServerConnection> {
        resolve_server_list(provided, &self.state.list)
    }

    /// 首页可见的服务器。
    pub fn visible_servers(
        &self,
        provided: &[ServerConnection],
    ) -> Vec<ServerConnection> {
        resolve_visible_servers(
            &self.all_servers(provided),
            &self.state.hidden,
        )
    }

    /// 添加或替换一个 HTTP 服务器，返回规范化后的连接。
    pub fn add_http(
        &mut self,
        mut conn: ServerConnection,
    ) -> Option<ServerConnection> {
        let ServerConnection::Http {
            http,
            auth_token,
            ..
        } = &mut conn
        else {
            return None;
        };
        let url = normalize_server_url(&http.url)?;
        http.url = url.clone();
        *auth_token = None;
        if let Some(index) = self.state.list.iter().position(|item| {
            matches!(
                item,
                ServerConnection::Http { http, .. } if http.url == url
            )
        }) {
            self.state.list[index] = conn.clone();
        } else {
            self.state.list.push(conn.clone());
        }
        Some(conn)
    }

    /// 移除持久化列表中的服务器，并确保不会把所有服务器都隐藏。
    pub fn remove(
        &mut self,
        key: &ServerKey,
        provided: &[ServerConnection],
    ) {
        self.state.list.retain(|item| match item {
            ServerConnection::Http { http, .. } => {
                http.url != key.as_str()
            }
            _ => true,
        });
        self.unhide_shown(provided);
    }

    /// 设置服务器的隐藏标记；首页必须至少显示一个，隐藏唯一可见项无效。
    pub fn set_hidden(
        &mut self,
        key: &ServerKey,
        hidden: bool,
        provided: &[ServerConnection],
    ) {
        if hidden
            && self
                .visible_servers(provided)
                .iter()
                .all(|conn| conn.key() == *key)
        {
            return;
        }
        self.state
            .hidden
            .insert(key.as_str().to_owned(), hidden);
    }

    /// 清除那些即使被标记隐藏也仍会在首页显示的服务器标记。
    pub fn unhide_shown(&mut self, provided: &[ServerConnection]) {
        let shown = self.visible_servers(provided);
        for conn in shown {
            let key = conn.key().into_string();
            if self.state.hidden.get(&key).copied().unwrap_or(false) {
                self.state.hidden.insert(key, false);
            }
        }
    }
}

impl Default for ServerRegistry {
    fn default() -> Self {
        Self::new()
    }
}
