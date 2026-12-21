// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 服务器连接、列表解析、健康检查状态机与插件服务器状态机。
//!
//! 对应 Electron 侧：
//! - `packages/app/src/runtime/server/registry.tsx`
//! - `packages/app/src/runtime/server/persistence.ts`
//! - `packages/app/src/runtime/server/health-machine.ts`
//! - `packages/app/src/runtime/server/plugin-machine.ts`
//!
//! 状态机保持纯函数：不读写时钟、不发请求，只返回下一状态与效果列表。
//! 真正的 HTTP 探测由 [`check_server_health`] 驱动。

mod connection;
mod health;
mod key;
pub mod launch;
mod plugin;
mod registry;

#[allow(unused_imports)]
pub(crate) use std::collections::BTreeMap;

pub use connection::{
    builtin, can_remove_server, local, loopback_origin, normalize_server_url,
    resolve_server_list, resolve_visible_servers, server_label, server_name,
    PluginServerStatus, PluginStage, ServerConnection, ServerHttpBase,
    ServerLabelCurrent,
};
pub use health::{
    can_use_server, check_server_health, create_server_health_state,
    endpoint_credentials, is_server_failed, is_server_healthy,
    is_server_incompatible, is_server_unauthorized,
    select_server_health, select_server_health_rank,
    select_server_health_record, select_server_hostname,
    select_server_indicator, select_server_version, transition_server_health,
    RetryWaiter, ServerEndpoint, ServerHealth, ServerHealthEffect,
    ServerHealthEvent, ServerHealthInput, ServerHealthSlot, ServerHealthState,
    ServerHealthTransition, ServerIndicator, ServerProbe, ServerProbeResult,
    SERVER_HEALTH_POLL_MS,
};
#[allow(unused_imports)]
pub(crate) use health::unchanged;
pub use key::ServerKey;
pub use plugin::{
    can_authenticate_plugin_server, create_plugin_server_state,
    select_plugin_status, transition_plugin_server, PluginEntrySnapshot,
    PluginEntryState, PluginServerEffect, PluginServerEvent, PluginServerState,
    PluginServerTransition, ReportedStage, PLUGIN_CONNECT_TIMEOUT_MS,
};
pub use registry::{ServerRegistry, ServerState, StoredProject};
