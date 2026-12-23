// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 路由表：把 HTTP 方法与路径映射到 handler。

use axum::Router;
use axum::extract::Extension;
use axum::middleware;
use axum::routing::{delete, get, patch, post};
use kernel::Kernel;

use crate::ServerOptions;
use crate::auth::{self, AuthConfig};
use crate::cors::{self, CorsOptions};
use crate::handlers;
use crate::pairing::PairingStore;

/// 构建绑定到指定内核的 HTTP 路由器。
pub fn router(kernel: Kernel, options: ServerOptions) -> Router {
    let ServerOptions {
        password,
        cors,
        urls,
    } = options;
    let info = crate::server_info::build(urls);
    let auth = AuthConfig::new(password);
    let cors = CorsOptions::new(cors);
    let pairing = PairingStore::default();
    Router::new()
        .route("/api/info", get(handlers::info))
        .route("/api/pair", post(handlers::pair))
        .route("/auth/connect/{code}", get(handlers::connect))
        .route(
            "/api/session",
            get(handlers::list_sessions).post(handlers::create_session),
        )
        .route(
            "/api/session/{session_id}",
            get(handlers::get_session).patch(handlers::update_session),
        )
        .route(
            "/api/session/{session_id}/agent",
            post(handlers::switch_agent),
        )
        .route(
            "/api/session/{session_id}/model",
            post(handlers::switch_model),
        )
        .route(
            "/api/session/{session_id}/context",
            get(handlers::session_context),
        )
        .route(
            "/api/session/{session_id}/diff",
            get(handlers::session_diff),
        )
        .route(
            "/api/session/{session_id}/message",
            get(handlers::session_messages),
        )
        .route(
            "/api/session/{session_id}/prompt",
            post(handlers::submit_prompt),
        )
        .route(
            "/api/session/{session_id}/compact",
            post(handlers::compact_session),
        )
        .route("/api/session/{session_id}/queue", get(handlers::list_queue))
        .route(
            "/api/session/{session_id}/queue/{queue_id}",
            delete(handlers::cancel_queue).patch(handlers::update_queue),
        )
        .route(
            "/api/session/{session_id}/command",
            post(handlers::run_command),
        )
        .route(
            "/api/session/{session_id}/interrupt",
            post(handlers::interrupt),
        )
        .route(
            "/api/session/{session_id}/permission",
            get(handlers::list_session_permissions).post(handlers::create_session_permission),
        )
        .route(
            "/api/session/{session_id}/permission/{request_id}",
            get(handlers::get_session_permission),
        )
        .route(
            "/api/session/{session_id}/permission/{request_id}/reply",
            post(handlers::reply_permission),
        )
        .route(
            "/api/session/{session_id}/form",
            get(handlers::list_session_forms).post(handlers::create_session_form),
        )
        .route(
            "/api/session/{session_id}/form/{form_id}",
            get(handlers::get_session_form).delete(handlers::cancel_session_form),
        )
        .route(
            "/api/session/{session_id}/form/{form_id}/reply",
            post(handlers::reply_session_form),
        )
        .route("/api/form", get(handlers::list_forms))
        .route(
            "/api/permission/request",
            get(handlers::list_permission_requests),
        )
        .route(
            "/api/permission/saved",
            get(handlers::list_saved_permissions),
        )
        .route(
            "/api/permission/saved/{id}",
            patch(handlers::update_saved_permission).delete(handlers::remove_saved_permission),
        )
        .route(
            "/api/experimental/session/{session_id}/log",
            get(handlers::session_log),
        )
        .route("/api/agent", get(handlers::list_agents))
        .route("/api/agent/{agent_id}", get(handlers::get_agent))
        .route("/api/command", get(handlers::list_commands))
        .route("/api/event", get(handlers::events))
        .route("/api/config", get(handlers::get_config))
        .route("/api/config/shell", get(handlers::list_shells))
        .route("/api/experimental/config", patch(handlers::update_config))
        .route("/api/provider", get(handlers::list_providers))
        .route("/api/provider/{provider_id}", get(handlers::get_provider))
        .route(
            "/api/experimental/provider/models",
            post(handlers::list_provider_models),
        )
        .route("/api/model", get(handlers::list_models))
        .route("/api/model/default", get(handlers::default_model))
        .route(
            "/api/credential",
            get(handlers::list_credentials).post(handlers::create_credential),
        )
        .route(
            "/api/credential/{credential_id}",
            patch(handlers::update_credential).delete(handlers::delete_credential),
        )
        .route(
            "/api/credential/{credential_id}/activate",
            post(handlers::activate_credential),
        )
        .route("/api/integration", get(handlers::list_integrations))
        .route(
            "/api/integration/{integration_id}",
            get(handlers::get_integration),
        )
        .route(
            "/api/experimental/integration/wellknown",
            post(handlers::add_integration_wellknown),
        )
        .route(
            "/api/integration/{integration_id}/connect/key",
            post(handlers::connect_integration_key),
        )
        .route(
            "/api/integration/{integration_id}/connect/external",
            post(handlers::connect_integration_external),
        )
        .route(
            "/api/integration/{integration_id}/connect/oauth",
            post(handlers::connect_integration_oauth),
        )
        .route(
            "/api/integration/{integration_id}/connect/oauth/{attempt_id}",
            get(handlers::oauth_attempt_status).delete(handlers::cancel_oauth_attempt),
        )
        .route(
            "/api/integration/{integration_id}/connect/oauth/{attempt_id}/complete",
            post(handlers::complete_oauth_attempt),
        )
        .route(
            "/api/integration/{integration_id}/connect/command",
            post(handlers::connect_integration_command),
        )
        .route(
            "/api/integration/{integration_id}/connect/command/{attempt_id}",
            get(handlers::command_attempt_status).delete(handlers::cancel_command_attempt),
        )
        .route("/api/plugin", get(handlers::list_plugins))
        .route("/api/plugin/gui", get(handlers::get_plugin_gui))
        .route("/api/plugin/check", post(handlers::check_plugins))
        .route("/api/plugin/update", post(handlers::update_plugins))
        .route(
            "/api/experimental/plugin/local",
            get(handlers::local_plugins),
        )
        .route(
            "/api/experimental/plugin/catalog",
            get(handlers::catalog_plugins),
        )
        .route(
            "/api/experimental/plugin/readme",
            get(handlers::plugin_readme),
        )
        .route(
            "/api/experimental/plugin/bundle",
            post(handlers::install_plugin),
        )
        .route(
            "/api/experimental/plugin/uninstall",
            post(handlers::uninstall_plugin),
        )
        .route(
            "/api/experimental/plugin/reload",
            post(handlers::reload_plugin),
        )
        .route(
            "/api/experimental/plugin/runtime/retry",
            post(handlers::runtime_retry),
        )
        .route(
            "/api/experimental/plugin/inbox",
            get(handlers::plugin_inbox_list),
        )
        .route(
            "/api/experimental/plugin/inbox/publish",
            post(handlers::publish_plugin_inbox),
        )
        .route(
            "/api/experimental/plugin/inbox/mark",
            post(handlers::mark_plugin_inbox),
        )
        .route(
            "/api/experimental/plugin/inbox/delete",
            post(handlers::delete_plugin_inbox),
        )
        .fallback(handlers::not_found)
        .with_state(kernel)
        .layer(Extension(pairing))
        .layer(Extension(auth.clone()))
        .layer(Extension(info))
        .layer(middleware::from_fn_with_state(auth, auth::authorize))
        .layer(middleware::from_fn_with_state(cors, cors::apply))
}
