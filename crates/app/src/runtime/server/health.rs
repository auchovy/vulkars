// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use std::collections::BTreeMap;

use client::{Client, ClientError};

use super::connection::{PluginStage, ServerHttpBase};
use super::key::ServerKey;

/// 一次 `/api/info` 探测的答案。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ServerProbeResult {
    /// 服务器应答；版本与主机名可能缺省。
    Healthy {
        /// 服务器报告的版本。
        version: Option<String>,
        /// 服务器报告的主机名。
        hostname: Option<String>,
    },
    /// 凭据被拒绝（HTTP 401）。
    Unauthorized,
    /// 无法连接或返回其他错误。
    Unreachable,
}

/// 界面看到的服务器健康状态。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ServerHealth {
    /// 健康。
    Healthy {
        /// 服务器报告的版本。
        version: Option<String>,
        /// 服务器报告的主机名。
        hostname: Option<String>,
    },
    /// 未授权。
    Unauthorized,
    /// 不可达。
    Unreachable,
    /// 等待当前端点的第一次应答。
    Checking {
        /// 端点是否由插件托管（会重新解析）。
        managed: bool,
    },
    /// 版本不兼容。
    Incompatible,
    /// 插件服务器正在启动。
    Starting,
    /// 插件服务器等待登录。
    Auth,
    /// 插件服务器已停止。
    Stopped,
}

/// 健康检查状态机的输入：服务器列表快照。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ServerHealthInput {
    /// 尚未就绪的插件服务器。
    Staged {
        /// 连接键。
        key: ServerKey,
        /// 插件阶段。
        stage: PluginStage,
    },
    /// 可探测的端点。
    Endpoint {
        /// 连接键。
        key: ServerKey,
        /// 端点信息。
        http: ServerHttpBase,
        /// 是否由插件托管。
        managed: bool,
    },
}

impl ServerHealthInput {
    /// 输入对应的连接键。
    pub fn key(&self) -> &ServerKey {
        match self {
            Self::Staged { key, .. } | Self::Endpoint { key, .. } => key,
        }
    }
}

/// 健康检查绑定的端点快照。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerEndpoint {
    /// 端点信息。
    pub http: ServerHttpBase,
    /// 端点凭据串：`url\npassword`。
    pub auth: String,
    /// 是否由插件托管。
    pub managed: bool,
}

/// 端点的凭据串，对应 TS `endpointCredentials`。
///
/// 密码或 URL 变化都会改变凭据串，从而被识别为另一个探测目标。
pub fn endpoint_credentials(http: &ServerHttpBase) -> String {
    format!(
        "{}\n{}",
        http.url,
        http.password.as_deref().unwrap_or("")
    )
}

/// 单个服务器的健康检查槽位。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ServerHealthSlot {
    /// 插件尚未就绪。
    Staged {
        /// 插件阶段。
        stage: PluginStage,
        /// 当前尝试编号。
        attempt: u32,
    },
    /// 首次探测进行中。
    Checking {
        /// 端点。
        endpoint: ServerEndpoint,
        /// 尝试编号。
        attempt: u32,
    },
    /// 已得到答案，等待下一次轮询。
    Settled {
        /// 端点。
        endpoint: ServerEndpoint,
        /// 最近一次答案。
        result: ServerProbeResult,
        /// 尝试编号。
        attempt: u32,
    },
    /// 后台轮询进行中，保留上次答案用于展示。
    Refreshing {
        /// 端点。
        endpoint: ServerEndpoint,
        /// 上次答案。
        result: ServerProbeResult,
        /// 尝试编号。
        attempt: u32,
    },
}

impl ServerHealthSlot {
    /// 当前尝试编号。
    pub fn attempt(&self) -> u32 {
        match self {
            Self::Staged { attempt, .. }
            | Self::Checking { attempt, .. }
            | Self::Settled { attempt, .. }
            | Self::Refreshing { attempt, .. } => *attempt,
        }
    }

    /// 槽位绑定的端点；尚未就绪时为 `None`。
    pub fn endpoint(&self) -> Option<&ServerEndpoint> {
        match self {
            Self::Staged { .. } => None,
            Self::Checking { endpoint, .. }
            | Self::Settled { endpoint, .. }
            | Self::Refreshing { endpoint, .. } => Some(endpoint),
        }
    }
}

/// 一次 `retry` 调用等待的目标：每个服务器至少等到给定尝试编号。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RetryWaiter {
    /// 调用方分配的标识，用于在效果里对应到外部回调。
    pub id: u64,
    /// 服务器键到目标尝试编号的映射。
    pub targets: BTreeMap<ServerKey, u32>,
}

/// 健康检查状态机的状态。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ServerHealthState {
    /// 每个服务器的槽位。
    pub entries: BTreeMap<ServerKey, ServerHealthSlot>,
    /// 等待探测完成的调用方。
    pub waiters: Vec<RetryWaiter>,
}

/// 一次被接受的探测答案及其凭据。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerProbe {
    /// 服务器键。
    pub key: ServerKey,
    /// 探测所用端点凭据串。
    pub auth: String,
    /// 探测结果。
    pub result: ServerProbeResult,
}

/// 健康检查状态机的事件。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ServerHealthEvent {
    /// 服务器列表同步。
    ServersSynced {
        /// 当前列表快照。
        servers: Vec<ServerHealthInput>,
    },
    /// 轮询定时器到期。
    PollDue,
    /// 请求立即重试全部服务器。
    RetryRequested {
        /// 调用方分配的 waiter 标识。
        waiter_id: u64,
    },
    /// 一次探测返回结果。
    ProbeSettled {
        /// 服务器键。
        key: ServerKey,
        /// 发起探测时的尝试编号。
        attempt: u32,
        /// 探测结果。
        result: ServerProbeResult,
    },
    /// 状态机销毁。
    Disposed,
}

/// 健康检查状态机产生的效果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ServerHealthEffect {
    /// 发起一次探测。
    Probe {
        /// 服务器键。
        key: ServerKey,
        /// 尝试编号。
        attempt: u32,
        /// 探测端点。
        http: ServerHttpBase,
    },
    /// 将探测结果通知监听者。
    NotifyProbe {
        /// 探测结果与凭据。
        probe: ServerProbe,
    },
    /// 启动轮询定时器。
    TimerStart {
        /// 轮询间隔（毫秒）。
        interval_ms: u64,
    },
    /// 停止轮询定时器。
    TimerStop,
    /// 解析对应的 retry 等待者。
    WaitersResolve {
        /// 需要触发的 waiter 标识。
        waiter_ids: Vec<u64>,
    },
}

/// 健康检查状态机的转移结果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerHealthTransition {
    /// 下一状态。
    pub state: ServerHealthState,
    /// 需要执行的效果。
    pub effects: Vec<ServerHealthEffect>,
}

/// 后台健康检查轮询间隔。
pub const SERVER_HEALTH_POLL_MS: u64 = 10_000;

/// 创建一个空的健康检查状态。
pub fn create_server_health_state() -> ServerHealthState {
    ServerHealthState::default()
}

/// 健康检查状态转移，对应 TS `transitionServerHealth`。
pub fn transition_server_health(
    state: ServerHealthState,
    event: ServerHealthEvent,
) -> ServerHealthTransition {
    match event {
        ServerHealthEvent::ServersSynced { servers } => {
            synced_servers(state, &servers)
        }
        ServerHealthEvent::PollDue => polled(state),
        ServerHealthEvent::RetryRequested { waiter_id } => {
            retried(state, waiter_id)
        }
        ServerHealthEvent::ProbeSettled {
            key,
            attempt,
            result,
        } => answered(state, &key, attempt, result),
        ServerHealthEvent::Disposed => disposed(state),
    }
}

pub(crate) fn unchanged(
    state: ServerHealthState,
) -> ServerHealthTransition {
    ServerHealthTransition {
        state,
        effects: Vec::new(),
    }
}

fn probe_effect(
    key: &ServerKey,
    endpoint: &ServerEndpoint,
    attempt: u32,
) -> ServerHealthEffect {
    ServerHealthEffect::Probe {
        key: key.clone(),
        attempt,
        http: endpoint.http.clone(),
    }
}

fn synced_servers(
    state: ServerHealthState,
    servers: &[ServerHealthInput],
) -> ServerHealthTransition {
    let mut entries = BTreeMap::new();
    let mut effects = Vec::new();
    let mut changed = false;
    for input in servers {
        let key = input.key().clone();
        let old = state.entries.get(&key);
        let next = listed(old, input);
        if old != Some(&next) {
            changed = true;
        }
        if let ServerHealthSlot::Checking {
            endpoint, attempt, ..
        } = &next
        {
            if old.map(ServerHealthSlot::attempt) != Some(*attempt) {
                effects.push(probe_effect(&key, endpoint, *attempt));
            }
        }
        entries.insert(key, next);
    }
    if entries.len() != state.entries.len() {
        changed = true;
    }
    if !changed {
        return ServerHealthTransition { state, effects };
    }
    settle(state, entries, effects)
}

fn listed(
    slot: Option<&ServerHealthSlot>,
    input: &ServerHealthInput,
) -> ServerHealthSlot {
    match input {
        ServerHealthInput::Staged { stage, .. } => {
            if let Some(ServerHealthSlot::Staged {
                stage: current,
                ..
            }) = slot
            {
                if current == stage {
                    return slot.cloned().expect("matched staged slot");
                }
            }
            ServerHealthSlot::Staged {
                stage: *stage,
                attempt: slot.map(ServerHealthSlot::attempt).unwrap_or(0),
            }
        }
        ServerHealthInput::Endpoint { http, managed, .. } => {
            let auth = endpoint_credentials(http);
            if let Some(existing) = slot.and_then(ServerHealthSlot::endpoint)
            {
                if existing.auth == auth {
                    if existing.managed == *managed {
                        return slot.cloned().expect("matched endpoint slot");
                    }
                    let mut next =
                        slot.cloned().expect("matched endpoint slot");
                    match &mut next {
                        ServerHealthSlot::Checking { endpoint, .. }
                        | ServerHealthSlot::Settled { endpoint, .. }
                        | ServerHealthSlot::Refreshing { endpoint, .. } => {
                            endpoint.managed = *managed;
                            return next;
                        }
                        ServerHealthSlot::Staged { .. } => {}
                    }
                }
            }
            ServerHealthSlot::Checking {
                endpoint: ServerEndpoint {
                    http: http.clone(),
                    auth,
                    managed: *managed,
                },
                attempt: slot.map(ServerHealthSlot::attempt).unwrap_or(0) + 1,
            }
        }
    }
}

fn polled(state: ServerHealthState) -> ServerHealthTransition {
    let mut entries = state.entries.clone();
    let mut effects = Vec::new();
    for (key, slot) in &state.entries {
        if let ServerHealthSlot::Settled {
            endpoint,
            result,
            attempt,
        } = slot
        {
            let next_attempt = attempt + 1;
            effects.push(probe_effect(key, endpoint, next_attempt));
            entries.insert(
                key.clone(),
                ServerHealthSlot::Refreshing {
                    endpoint: endpoint.clone(),
                    result: result.clone(),
                    attempt: next_attempt,
                },
            );
        }
    }
    if effects.is_empty() {
        return unchanged(state);
    }
    ServerHealthTransition {
        state: ServerHealthState {
            entries,
            waiters: state.waiters,
        },
        effects,
    }
}

fn retried(
    state: ServerHealthState,
    waiter_id: u64,
) -> ServerHealthTransition {
    let mut entries = state.entries.clone();
    let mut targets = BTreeMap::new();
    let mut effects = Vec::new();
    for (key, slot) in &state.entries {
        let next = match slot {
            ServerHealthSlot::Staged { .. } => continue,
            ServerHealthSlot::Checking { endpoint, attempt } => {
                ServerHealthSlot::Checking {
                    endpoint: endpoint.clone(),
                    attempt: attempt + 1,
                }
            }
            ServerHealthSlot::Settled {
                endpoint,
                result,
                attempt,
            } => ServerHealthSlot::Refreshing {
                endpoint: endpoint.clone(),
                result: result.clone(),
                attempt: attempt + 1,
            },
            ServerHealthSlot::Refreshing {
                endpoint,
                result,
                attempt,
            } => ServerHealthSlot::Refreshing {
                endpoint: endpoint.clone(),
                result: result.clone(),
                attempt: attempt + 1,
            },
        };
        let attempt = next.attempt();
        if let Some(endpoint) = next.endpoint() {
            effects.push(probe_effect(key, endpoint, attempt));
        }
        entries.insert(key.clone(), next);
        targets.insert(key.clone(), attempt);
    }
    if targets.is_empty() {
        return ServerHealthTransition {
            state,
            effects: vec![ServerHealthEffect::WaitersResolve {
                waiter_ids: vec![waiter_id],
            }],
        };
    }
    let mut waiters = state.waiters;
    waiters.push(RetryWaiter { id: waiter_id, targets });
    effects.push(ServerHealthEffect::TimerStart {
        interval_ms: SERVER_HEALTH_POLL_MS,
    });
    ServerHealthTransition {
        state: ServerHealthState { entries, waiters },
        effects,
    }
}

fn answered(
    state: ServerHealthState,
    key: &ServerKey,
    event_attempt: u32,
    result: ServerProbeResult,
) -> ServerHealthTransition {
    let Some(slot) = state.entries.get(key) else {
        return unchanged(state);
    };
    let endpoint = match slot {
        ServerHealthSlot::Checking { endpoint, attempt }
        | ServerHealthSlot::Refreshing {
            endpoint, attempt, ..
        } if *attempt == event_attempt => endpoint.clone(),
        _ => return unchanged(state),
    };
    let mut entries = state.entries.clone();
    entries.insert(
        key.clone(),
        ServerHealthSlot::Settled {
            endpoint: endpoint.clone(),
            result: result.clone(),
            attempt: event_attempt,
        },
    );
    let effects = vec![ServerHealthEffect::NotifyProbe {
        probe: ServerProbe {
            key: key.clone(),
            auth: endpoint.auth,
            result,
        },
    }];
    settle(state, entries, effects)
}

fn settle(
    state: ServerHealthState,
    entries: BTreeMap<ServerKey, ServerHealthSlot>,
    mut effects: Vec<ServerHealthEffect>,
) -> ServerHealthTransition {
    let mut next_waiters = Vec::new();
    let mut resolved = Vec::new();
    for waiter in &state.waiters {
        let mut targets = BTreeMap::new();
        for (key, attempt) in &waiter.targets {
            if !answered_since(entries.get(key), *attempt) {
                targets.insert(key.clone(), *attempt);
            }
        }
        if targets.is_empty() {
            resolved.push(waiter.id);
        } else if targets.len() == waiter.targets.len() {
            next_waiters.push(waiter.clone());
        } else {
            next_waiters.push(RetryWaiter {
                id: waiter.id,
                targets,
            });
        }
    }
    let next = ServerHealthState {
        entries,
        waiters: next_waiters,
    };
    let was_polling = polling(&state);
    let now_polling = polling(&next);
    if !was_polling && now_polling {
        effects.push(ServerHealthEffect::TimerStart {
            interval_ms: SERVER_HEALTH_POLL_MS,
        });
    }
    if was_polling && !now_polling {
        effects.push(ServerHealthEffect::TimerStop);
    }
    if !resolved.is_empty() {
        effects.push(ServerHealthEffect::WaitersResolve {
            waiter_ids: resolved,
        });
    }
    ServerHealthTransition {
        state: next,
        effects,
    }
}

fn answered_since(slot: Option<&ServerHealthSlot>, attempt: u32) -> bool {
    match slot {
        None | Some(ServerHealthSlot::Staged { .. }) => true,
        Some(ServerHealthSlot::Settled {
            attempt: settled, ..
        }) => *settled >= attempt,
        Some(ServerHealthSlot::Checking { .. })
        | Some(ServerHealthSlot::Refreshing { .. }) => false,
    }
}

fn polling(state: &ServerHealthState) -> bool {
    state
        .entries
        .values()
        .any(|slot| !matches!(slot, ServerHealthSlot::Staged { .. }))
}

fn disposed(state: ServerHealthState) -> ServerHealthTransition {
    if state.entries.is_empty() && state.waiters.is_empty() {
        return unchanged(state);
    }
    let mut effects = Vec::new();
    if polling(&state) {
        effects.push(ServerHealthEffect::TimerStop);
    }
    let ids: Vec<u64> = state.waiters.iter().map(|slot| slot.id).collect();
    if !ids.is_empty() {
        effects.push(ServerHealthEffect::WaitersResolve { waiter_ids: ids });
    }
    ServerHealthTransition {
        state: create_server_health_state(),
        effects,
    }
}

/// 每个服务器当前的健康状态，对应 TS `selectServerHealthRecord`。
pub fn select_server_health_record(
    state: &ServerHealthState,
) -> BTreeMap<ServerKey, ServerHealth> {
    state
        .entries
        .iter()
        .map(|(key, slot)| (key.clone(), select_server_health(slot)))
        .collect()
}

/// 把槽位折叠成界面可见的健康状态。
pub fn select_server_health(slot: &ServerHealthSlot) -> ServerHealth {
    match slot {
        ServerHealthSlot::Staged { stage, .. } => match stage {
            PluginStage::Stopped => ServerHealth::Stopped,
            PluginStage::Starting => ServerHealth::Starting,
            PluginStage::Auth => ServerHealth::Auth,
            PluginStage::Failed => ServerHealth::Unreachable,
            PluginStage::Incompatible => ServerHealth::Incompatible,
        },
        ServerHealthSlot::Checking { endpoint, .. } => ServerHealth::Checking {
            managed: endpoint.managed,
        },
        ServerHealthSlot::Settled { result, .. }
        | ServerHealthSlot::Refreshing { result, .. } => match result {
            ServerProbeResult::Healthy { version, hostname } => {
                ServerHealth::Healthy {
                    version: version.clone(),
                    hostname: hostname.clone(),
                }
            }
            ServerProbeResult::Unauthorized => ServerHealth::Unauthorized,
            ServerProbeResult::Unreachable => ServerHealth::Unreachable,
        },
    }
}

/// 服务器是否健康。
pub fn is_server_healthy(health: Option<&ServerHealth>) -> bool {
    matches!(health, Some(ServerHealth::Healthy { .. }))
}

/// 服务器是否可以使用：健康、检查中或尚未检查。
pub fn can_use_server(health: Option<&ServerHealth>) -> bool {
    match health {
        None => true,
        Some(ServerHealth::Healthy { .. })
        | Some(ServerHealth::Checking { .. }) => true,
        Some(_) => false,
    }
}

/// 最近一次答案或插件阶段是否表明服务器不可用。
pub fn is_server_failed(health: Option<&ServerHealth>) -> bool {
    matches!(
        health,
        Some(ServerHealth::Unreachable)
            | Some(ServerHealth::Unauthorized)
            | Some(ServerHealth::Incompatible)
    )
}

/// 服务器是否未授权。
pub fn is_server_unauthorized(health: Option<&ServerHealth>) -> bool {
    matches!(health, Some(ServerHealth::Unauthorized))
}

/// 服务器是否版本不兼容。
pub fn is_server_incompatible(health: Option<&ServerHealth>) -> bool {
    matches!(health, Some(ServerHealth::Incompatible))
}

/// 服务器报告的版本。
pub fn select_server_version(
    health: Option<&ServerHealth>,
) -> Option<&str> {
    match health {
        Some(ServerHealth::Healthy { version, .. }) => version.as_deref(),
        _ => None,
    }
}

/// 服务器报告的主机名。
pub fn select_server_hostname(
    health: Option<&ServerHealth>,
) -> Option<&str> {
    match health {
        Some(ServerHealth::Healthy { hostname, .. }) => {
            hostname.as_deref()
        }
        _ => None,
    }
}

/// 排序权重：健康在前，等待中其次，失败在后。
pub fn select_server_health_rank(health: Option<&ServerHealth>) -> u8 {
    if is_server_healthy(health) {
        return 0;
    }
    if is_server_failed(health) {
        return 2;
    }
    1
}

/// 服务器行显示的状态标记。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServerIndicator {
    /// 未知或尚未检查。
    Unknown,
    /// 需要登录。
    Auth,
    /// 正在连接。
    Connecting,
    /// 健康。
    Healthy,
    /// 不可达。
    Unreachable,
    /// 不兼容。
    Incompatible,
}

impl ServerIndicator {
    /// 与 TS 返回值一致的标识文本。
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Unknown => "unknown",
            Self::Auth => "auth",
            Self::Connecting => "connecting",
            Self::Healthy => "healthy",
            Self::Unreachable => "unreachable",
            Self::Incompatible => "incompatible",
        }
    }
}

/// 选择服务器行的状态标记，对应 TS `selectServerIndicator`。
pub fn select_server_indicator(
    health: Option<&ServerHealth>,
) -> ServerIndicator {
    match health {
        None | Some(ServerHealth::Stopped) => ServerIndicator::Unknown,
        Some(ServerHealth::Auth) | Some(ServerHealth::Unauthorized) => {
            ServerIndicator::Auth
        }
        Some(ServerHealth::Starting) => ServerIndicator::Connecting,
        Some(ServerHealth::Checking { managed }) => {
            if *managed {
                ServerIndicator::Connecting
            } else {
                ServerIndicator::Unknown
            }
        }
        Some(ServerHealth::Healthy { .. }) => ServerIndicator::Healthy,
        Some(ServerHealth::Unreachable) => ServerIndicator::Unreachable,
        Some(ServerHealth::Incompatible) => ServerIndicator::Incompatible,
    }
}

/// 探测一个 HTTP 服务器：`/api/info` 应答即健康，401 为未授权。
///
/// 目前 `Client` 不接受 Basic 密码，调用方需在接线前补齐。
pub async fn check_server_health(client: &Client) -> ServerProbeResult {
    match client.info().await {
        Ok(info) => ServerProbeResult::Healthy {
            version: Some(info.version),
            hostname: None,
        },
        Err(ClientError::Status { status: 401, .. }) => {
            ServerProbeResult::Unauthorized
        }
        Err(_) => ServerProbeResult::Unreachable,
    }
}
