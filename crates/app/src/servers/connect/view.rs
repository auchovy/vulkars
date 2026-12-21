// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use super::error::{
    ServerConnectErrorContext, format_server_connect_error, server_connect_error_field,
};
use super::state::{
    ConnectMethod, ServerConnectDraft, ServerConnectField, ServerConnectState,
    ServerConnectStatus, ServerConnectTarget,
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

    ServerConnectView {
        scanning: status == ServerConnectStatus::Scanning,
        busy: status == ServerConnectStatus::Submitting,
        disabled: status != ServerConnectStatus::Editing,
        can_submit: status == ServerConnectStatus::Editing && !primary.trim().is_empty(),
        signed_out: matches!(
            state.target(),
            ServerConnectTarget::Edit { original } if original.unauthorized
        ),
        error: error.map(|error| {
            format_server_connect_error(error, context, draft.method)
        }),
        error_field: server_connect_error_field(error, draft.method),
        draft,
    }
}
