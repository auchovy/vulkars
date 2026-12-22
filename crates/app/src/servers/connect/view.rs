// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use super::error::{
    ServerConnectErrorContext, format_server_connect_error, server_connect_error_field,
};
use super::state::{
    ConnectMethod, SERVER_CONNECT_BACKEND_SUPPORTED, ServerConnectDraft, ServerConnectField,
    ServerConnectState, ServerConnectStatus, ServerConnectTarget,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerConnectView {
    pub scanning: bool,
    pub busy: bool,
    pub disabled: bool,
    pub can_submit: bool,
    pub signed_out: bool,
    pub draft: ServerConnectDraft,
    pub error: Option<String>,
    pub error_field: Option<ServerConnectField>,
    /// 当前功能不可用时的说明，显示在表单内。
    pub notice: Option<String>,
}

pub fn select_server_connect_view(
    state: &ServerConnectState,
    context: &ServerConnectErrorContext<'_>,
) -> ServerConnectView {
    let draft = state.draft().clone();
    let primary = match draft.method {
        ConnectMethod::Link => draft.link.clone(),
        ConnectMethod::Password => draft.url.clone(),
    };
    let error = state.error();
    let status = state.status();
    let supported = SERVER_CONNECT_BACKEND_SUPPORTED;

    ServerConnectView {
        scanning: status == ServerConnectStatus::Scanning,
        busy: status == ServerConnectStatus::Submitting,
        disabled: status != ServerConnectStatus::Editing,
        can_submit: supported
            && status == ServerConnectStatus::Editing
            && !primary.trim().is_empty(),
        signed_out: matches!(
            state.target(),
            ServerConnectTarget::Edit { original } if original.unauthorized
        ),
        error: error.map(|error| format_server_connect_error(error, context, draft.method)),
        error_field: server_connect_error_field(error, draft.method),
        notice: (!supported)
            .then(|| "当前版本尚未接入服务器连接后端，暂时无法连接或添加服务器。".to_string()),
        draft,
    }
}
