// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 收件箱真实数据源聚合：把跨会话的权限请求、待答复表单、失败会话与插件消息
//! 投影成 [`InboxItem`]。
//!
//! 定时任务与知识库的收件箱来源依赖服务端尚未提供的接口，当前保持为空；
//! 会话失败没有服务端字段，由客户端从 `session.turn.failed` 等实时事件记录。

use std::collections::{HashMap, HashSet};

use protocol::form::FormInfo as WireForm;
use protocol::id::{FormId, PermissionId, SessionId};
use protocol::permission::PermissionRequest as WirePermission;
use protocol::plugin::{InboxRecord, InboxStatus as WireInboxStatus};
use protocol::session::SessionInfo;

use super::model::{
    FormInfo, InboxItem, InboxStatus, PermissionRequest, PluginInboxRecord, SessionRef, permission_item,
    plugin_item, plugin_item_key, question_item, session_failure_item,
};

/// 本地服务端连接在收件箱键里的标识，与打开会话路由使用的地址一致。
pub fn server_key() -> String {
    crate::runtime::backend::server_url()
}

/// 收件箱跨会话数据源的缓存；所有方法只维护原始数据，条目由 [`Self::items`] 统一投影。
#[derive(Default)]
pub struct InboxSources {
    permissions: Vec<WirePermission>,
    forms: Vec<WireForm>,
    plugins: Vec<InboxRecord>,
    failed: HashSet<SessionId>,
}

impl InboxSources {
    pub fn set_permissions(&mut self, requests: Vec<WirePermission>) {
        self.permissions = requests;
    }

    pub fn add_permission(&mut self, request: WirePermission) {
        self.remove_permission(&request.id);
        self.permissions.push(request);
    }

    pub fn remove_permission(&mut self, id: &PermissionId) {
        self.permissions.retain(|request| &request.id != id);
    }

    pub fn set_forms(&mut self, forms: Vec<WireForm>) {
        self.forms = forms;
    }

    pub fn add_form(&mut self, form: WireForm) {
        self.remove_form(&form.id);
        self.forms.push(form);
    }

    pub fn remove_form(&mut self, id: &FormId) {
        self.forms.retain(|form| &form.id != id);
    }

    pub fn set_plugins(&mut self, plugins: Vec<InboxRecord>) {
        self.plugins = plugins;
    }

    pub fn record_failure(&mut self, session_id: SessionId) {
        self.failed.insert(session_id);
    }

    pub fn clear_failure(&mut self, session_id: &SessionId) {
        self.failed.remove(session_id);
    }

    /// 把各数据源投影为收件箱条目；会话标题等元数据由调用方传入的会话列表提供。
    pub fn items(&self, sessions: &[SessionInfo]) -> Vec<InboxItem> {
        let server = server_key();
        let index: HashMap<&SessionId, &SessionInfo> = sessions
            .iter()
            .map(|session| (&session.id, session))
            .collect();
        let reference = |session_id: &SessionId| match index.get(session_id) {
            Some(session) => (
                SessionRef {
                    id: session.id.to_string(),
                    title: session.title.clone(),
                    project_id: None,
                },
                session.updated_at,
            ),
            None => (
                SessionRef {
                    id: session_id.to_string(),
                    title: None,
                    project_id: None,
                },
                0,
            ),
        };

        let mut items = Vec::new();
        for request in &self.permissions {
            let (session, created_at) = reference(&request.session_id);
            items.push(permission_item(
                &server,
                &session,
                &PermissionRequest {
                    id: request.id.to_string(),
                    action: request.action.clone(),
                    resources: request.resources.clone(),
                },
                created_at,
            ));
        }
        for form in &self.forms {
            let (session, created_at) = reference(&form.session_id);
            items.push(question_item(
                &server,
                &session,
                &FormInfo {
                    id: form.id.to_string(),
                    title: form.title.clone(),
                },
                created_at,
            ));
        }
        for session_id in &self.failed {
            if !index.contains_key(session_id) {
                continue;
            }
            let (session, created_at) = reference(session_id);
            items.push(session_failure_item(&server, &session, created_at));
        }
        for record in &self.plugins {
            items.push(plugin_item(
                &server,
                &PluginInboxRecord {
                    id: record.id.clone(),
                    plugin: record.plugin.to_string(),
                    status: match record.status {
                        WireInboxStatus::Pending => InboxStatus::Pending,
                        WireInboxStatus::Done => InboxStatus::Done,
                        WireInboxStatus::Failed => InboxStatus::Failed,
                    },
                    title: record.title.clone(),
                    summary: record.summary.clone(),
                    created_at: record.created_at,
                    expires_at: record.expires_at,
                    seen: record.seen,
                },
            ));
        }
        items
    }

    /// 插件消息的服务端已读状态，键与 [`plugin_item`] 一致。
    pub fn plugin_seen(&self) -> Vec<(String, bool)> {
        let server = server_key();
        self.plugins
            .iter()
            .map(|record| {
                (
                    plugin_item_key(&server, record.plugin.as_str(), &record.id),
                    record.seen,
                )
            })
            .collect()
    }
}
