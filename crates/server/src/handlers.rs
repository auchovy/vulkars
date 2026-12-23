// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 请求处理入口：按域拆分为会话、权限、配置、provider、模型、凭据与代理。
//!
//! 这里只做 HTTP 参数解析与响应包装，业务状态全部通过 [`kernel::Kernel`] 读写。

mod agent;
mod config;
mod credential;
mod form;
mod integration;
mod model;
mod permission;
mod plugin;
mod provider;
mod server;
mod session;

pub use agent::{get_agent, list_agents, list_commands};
pub use config::{get_config, list_shells, update_config};
pub use credential::{
    activate_credential, create_credential, delete_credential, list_credentials, update_credential,
};
pub use form::{
    cancel_session_form, create_session_form, get_session_form, list_forms, list_session_forms,
    reply_session_form,
};
pub use integration::{
    add_integration_wellknown, cancel_command_attempt, cancel_oauth_attempt,
    command_attempt_status, complete_oauth_attempt, connect_integration_command,
    connect_integration_external, connect_integration_key, connect_integration_oauth,
    get_integration, list_integrations, oauth_attempt_status,
};
pub use model::{default_model, list_models};
pub use permission::{
    create_session_permission, get_session_permission, list_permission_requests,
    list_saved_permissions, list_session_permissions, remove_saved_permission, reply_permission,
    update_saved_permission,
};
pub use plugin::{
    catalog_plugins, check_plugins, delete_plugin_inbox, get_plugin_gui, install_plugin,
    list_plugins, local_plugins, mark_plugin_inbox, plugin_inbox_list, plugin_readme,
    publish_plugin_inbox, reload_plugin, runtime_retry, uninstall_plugin, update_plugins,
};
pub use provider::{get_provider, list_provider_models, list_providers};
pub use server::{connect, info, pair};
pub use session::{
    cancel_queue, compact_session, create_session, events, get_session, interrupt, list_queue,
    list_sessions, run_command, session_context, session_diff, session_log, session_messages,
    submit_prompt, switch_agent, switch_model, update_queue, update_session,
};

use axum::Json;
use axum::extract::Query;
use axum::extract::rejection::{JsonRejection, QueryRejection};
use serde::de::DeserializeOwned;

use crate::error::ApiError;

/// 未匹配任何路由时的 404 响应。
pub async fn not_found() -> ApiError {
    ApiError::not_found("not found")
}

pub(crate) fn parse_json<T>(body: Result<Json<T>, JsonRejection>) -> Result<T, ApiError> {
    body.map(|Json(value)| value)
        .map_err(|rejection| ApiError::bad_request(rejection.body_text()))
}

/// 解析允许空请求体的 JSON：空白体视为 `T::default()`。
pub(crate) fn parse_optional_json<T>(body: &str) -> Result<T, ApiError>
where
    T: DeserializeOwned + Default,
{
    if body.trim().is_empty() {
        return Ok(T::default());
    }
    serde_json::from_str::<T>(body)
        .map_err(|error| ApiError::bad_request(format!("invalid request body: {error}")))
}

pub(crate) fn parse_query<T>(query: Result<Query<T>, QueryRejection>) -> Result<T, ApiError> {
    query
        .map(|Query(value)| value)
        .map_err(|rejection| ApiError::bad_request(rejection.body_text()))
}
