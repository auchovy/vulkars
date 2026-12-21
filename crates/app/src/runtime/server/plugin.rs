// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use super::connection::{PluginServerStatus, PluginStage, ServerHttpBase};

/// 插件服务器 `ServerEntry.state` 的对应物（含 `ready`）。
///
/// 在 `plugin` 模块中以 `ServerState` 的名字重导出。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PluginEntryState {
    /// 未运行。
    Stopped,
    /// 正在启动。
    Starting,
    /// 等待登录。
    Auth,
    /// 已就绪。
    Ready,
    /// 启动失败。
    Failed,
    /// 不兼容。
    Incompatible,
}

/// 插件连接等待登录的超时时间（毫秒）。
pub const PLUGIN_CONNECT_TIMEOUT_MS: u64 = 120_000;

/// 从插件 `ServerEntry` 读取的纯值快照。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginEntrySnapshot {
    /// 插件报告的阶段。
    pub state: PluginEntryState,
    /// 就绪时的端点。
    pub http: Option<ServerHttpBase>,
}

/// 登录进行中时插件报告的阶段。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReportedStage {
    /// 需要登录。
    Auth,
    /// 正在启动。
    Starting,
}

impl ReportedStage {
    /// 转换回阶段枚举。
    pub fn stage(self) -> PluginStage {
        match self {
            Self::Auth => PluginStage::Auth,
            Self::Starting => PluginStage::Starting,
        }
    }
}

/// 一个插件贡献服务器的状态机状态。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PluginServerState {
    /// 普通阶段。
    Stage {
        /// 插件阶段。
        status: PluginStage,
        /// 尝试/世代编号。
        attempt: u32,
    },
    /// 就绪，携带端点。
    Ready {
        /// 尝试/世代编号。
        attempt: u32,
        /// 端点。
        http: ServerHttpBase,
    },
    /// 用户已发起登录，等待插件报告就绪或超时。
    Authenticating {
        /// 尝试/世代编号。
        attempt: u32,
        /// 登录结束但未就绪时回退到的阶段。
        reported: ReportedStage,
        /// 就绪后要触发的回调标识。
        callbacks: Vec<u64>,
    },
}

impl PluginServerState {
    /// 当前尝试/世代编号。
    pub fn attempt(&self) -> u32 {
        match self {
            Self::Stage { attempt, .. }
            | Self::Ready { attempt, .. }
            | Self::Authenticating { attempt, .. } => *attempt,
        }
    }
}

/// 插件服务器状态机的事件。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PluginServerEvent {
    /// 插件报告了新快照。
    EntryUpdated {
        /// 新快照。
        entry: PluginEntrySnapshot,
    },
    /// 用户请求登录。
    Authenticate {
        /// 就绪后触发的回调标识。
        on_connected: Option<u64>,
    },
    /// 插件报告的连接尝试结束。
    ConnectSettled {
        /// 尝试编号。
        attempt: u32,
        /// 连接是否成功。
        ready: bool,
    },
    /// 登录等待超时。
    ConnectTimedOut {
        /// 尝试编号。
        attempt: u32,
    },
    /// 服务器从列表移除。
    Disposed,
}

/// 插件服务器状态机产生的效果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PluginServerEffect {
    /// 请插件连接，并启动超时计时器。
    Connect {
        /// 尝试编号。
        attempt: u32,
        /// 超时毫秒数。
        timeout_ms: u64,
    },
    /// 取消超时计时器。
    TimeoutCancel,
    /// 通知登录已完成，触发回调。
    NotifyConnected {
        /// 需要触发的回调标识。
        callbacks: Vec<u64>,
    },
}

/// 插件服务器状态机的转移结果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginServerTransition {
    /// 下一状态。
    pub state: PluginServerState,
    /// 需要执行的效果。
    pub effects: Vec<PluginServerEffect>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum PluginTarget {
    Stage(PluginStage),
    Ready(ServerHttpBase),
}

fn plugin_target(entry: &PluginEntrySnapshot) -> PluginTarget {
    match entry.state {
        PluginEntryState::Ready => match &entry.http {
            Some(http) => PluginTarget::Ready(ServerHttpBase {
                url: http.url.clone(),
                password: http.password.clone(),
            }),
            // 报告 ready 却没有端点无法访问，永远不显示为就绪。
            None => PluginTarget::Stage(PluginStage::Failed),
        },
        PluginEntryState::Stopped => {
            PluginTarget::Stage(PluginStage::Stopped)
        }
        PluginEntryState::Starting => {
            PluginTarget::Stage(PluginStage::Starting)
        }
        PluginEntryState::Auth => PluginTarget::Stage(PluginStage::Auth),
        PluginEntryState::Failed => PluginTarget::Stage(PluginStage::Failed),
        PluginEntryState::Incompatible => {
            PluginTarget::Stage(PluginStage::Incompatible)
        }
    }
}

fn plugin_state_from_target(
    target: PluginTarget,
    attempt: u32,
) -> PluginServerState {
    match target {
        PluginTarget::Stage(status) => {
            PluginServerState::Stage { status, attempt }
        }
        PluginTarget::Ready(http) => {
            PluginServerState::Ready { attempt, http }
        }
    }
}

fn plugin_target_matches(
    state: &PluginServerState,
    target: &PluginTarget,
) -> bool {
    match (state, target) {
        (
            PluginServerState::Stage { status, .. },
            PluginTarget::Stage(next),
        ) => status == next,
        (PluginServerState::Ready { http, .. }, PluginTarget::Ready(next)) => {
            http == next
        }
        _ => false,
    }
}

fn plugin_unchanged(
    state: PluginServerState,
) -> PluginServerTransition {
    PluginServerTransition {
        state,
        effects: Vec::new(),
    }
}

/// 由插件条目快照创建初始状态，对应 TS `createPluginServerState`。
pub fn create_plugin_server_state(
    entry: PluginEntrySnapshot,
) -> PluginServerState {
    let target = plugin_target(&entry);
    plugin_state_from_target(target, 0)
}

/// 插件服务器状态转移，对应 TS `transitionPluginServer`。
pub fn transition_plugin_server(
    state: PluginServerState,
    event: PluginServerEvent,
) -> PluginServerTransition {
    match event {
        PluginServerEvent::EntryUpdated { entry } => {
            plugin_updated(state, &entry)
        }
        PluginServerEvent::Authenticate { on_connected } => {
            plugin_authenticate(state, on_connected)
        }
        PluginServerEvent::Disposed => plugin_disposed(state),
        PluginServerEvent::ConnectTimedOut { attempt } => {
            plugin_connect_finished(state, attempt, false, true)
        }
        PluginServerEvent::ConnectSettled { attempt, ready } => {
            plugin_connect_finished(state, attempt, ready, false)
        }
    }
}

fn plugin_updated(
    state: PluginServerState,
    entry: &PluginEntrySnapshot,
) -> PluginServerTransition {
    let target = plugin_target(entry);
    match state {
        PluginServerState::Authenticating {
            attempt,
            reported,
            callbacks,
        } => match target {
            PluginTarget::Ready(http) => {
                let mut effects = vec![PluginServerEffect::TimeoutCancel];
                if !callbacks.is_empty() {
                    effects.push(PluginServerEffect::NotifyConnected {
                        callbacks,
                    });
                }
                PluginServerTransition {
                    state: PluginServerState::Ready { attempt, http },
                    effects,
                }
            }
            PluginTarget::Stage(
                stage @ (PluginStage::Auth | PluginStage::Starting),
            ) => {
                let next_reported = if stage == PluginStage::Auth {
                    ReportedStage::Auth
                } else {
                    ReportedStage::Starting
                };
                if next_reported == reported {
                    PluginServerTransition {
                        state: PluginServerState::Authenticating {
                            attempt,
                            reported,
                            callbacks,
                        },
                        effects: Vec::new(),
                    }
                } else {
                    PluginServerTransition {
                        state: PluginServerState::Authenticating {
                            attempt,
                            reported: next_reported,
                            callbacks,
                        },
                        effects: Vec::new(),
                    }
                }
            }
            PluginTarget::Stage(stage) => PluginServerTransition {
                state: PluginServerState::Stage {
                    status: stage,
                    attempt,
                },
                effects: vec![PluginServerEffect::TimeoutCancel],
            },
        },
        other => {
            if plugin_target_matches(&other, &target) {
                return plugin_unchanged(other);
            }
            let attempt = other.attempt();
            PluginServerTransition {
                state: plugin_state_from_target(target, attempt),
                effects: Vec::new(),
            }
        }
    }
}

fn plugin_authenticate(
    state: PluginServerState,
    on_connected: Option<u64>,
) -> PluginServerTransition {
    match state {
        PluginServerState::Stage {
            status: PluginStage::Auth,
            attempt,
        } => {
            let attempt = attempt + 1;
            let callbacks = on_connected.into_iter().collect();
            PluginServerTransition {
                state: PluginServerState::Authenticating {
                    attempt,
                    reported: ReportedStage::Auth,
                    callbacks,
                },
                effects: vec![PluginServerEffect::Connect {
                    attempt,
                    timeout_ms: PLUGIN_CONNECT_TIMEOUT_MS,
                }],
            }
        }
        PluginServerState::Authenticating {
            attempt,
            reported,
            mut callbacks,
        } => {
            if let Some(callback) = on_connected {
                callbacks.push(callback);
                return PluginServerTransition {
                    state: PluginServerState::Authenticating {
                        attempt,
                        reported,
                        callbacks,
                    },
                    effects: Vec::new(),
                };
            }
            PluginServerTransition {
                state: PluginServerState::Authenticating {
                    attempt,
                    reported,
                    callbacks,
                },
                effects: Vec::new(),
            }
        }
        other => plugin_unchanged(other),
    }
}

fn plugin_disposed(state: PluginServerState) -> PluginServerTransition {
    if matches!(
        &state,
        PluginServerState::Stage {
            status: PluginStage::Stopped,
            ..
        }
    ) {
        return plugin_unchanged(state);
    }
    let attempt = state.attempt();
    let cancelling = matches!(
        &state,
        PluginServerState::Authenticating { .. }
    );
    PluginServerTransition {
        state: PluginServerState::Stage {
            status: PluginStage::Stopped,
            attempt,
        },
        effects: if cancelling {
            vec![PluginServerEffect::TimeoutCancel]
        } else {
            Vec::new()
        },
    }
}

fn plugin_connect_finished(
    state: PluginServerState,
    event_attempt: u32,
    ready: bool,
    timed_out: bool,
) -> PluginServerTransition {
    let (current, reported) = match &state {
        PluginServerState::Authenticating {
            attempt, reported, ..
        } => (*attempt, *reported),
        _ => return plugin_unchanged(state),
    };
    if event_attempt != current {
        return plugin_unchanged(state);
    }
    if timed_out {
        return PluginServerTransition {
            state: PluginServerState::Stage {
                status: reported.stage(),
                attempt: current,
            },
            effects: Vec::new(),
        };
    }
    if ready {
        return plugin_unchanged(state);
    }
    PluginServerTransition {
        state: PluginServerState::Stage {
            status: reported.stage(),
            attempt: current,
        },
        effects: vec![PluginServerEffect::TimeoutCancel],
    }
}

/// 应用看到并连接的插件服务器状态；登录进行中显示为 Starting。
pub fn select_plugin_status(
    state: &PluginServerState,
) -> PluginServerStatus {
    match state {
        PluginServerState::Ready { http, .. } => {
            PluginServerStatus::Ready { http: http.clone() }
        }
        PluginServerState::Authenticating { .. } => {
            PluginServerStatus::Starting
        }
        PluginServerState::Stage { status, .. } => match status {
            PluginStage::Stopped => PluginServerStatus::Stopped,
            PluginStage::Starting => PluginServerStatus::Starting,
            PluginStage::Auth => PluginServerStatus::Auth,
            PluginStage::Failed => PluginServerStatus::Failed,
            PluginStage::Incompatible => {
                PluginServerStatus::Incompatible
            }
        },
    }
}

/// 服务器是否等待登录，或登录进行中可加入。
pub fn can_authenticate_plugin_server(
    state: &PluginServerState,
) -> bool {
    matches!(
        state,
        PluginServerState::Stage {
            status: PluginStage::Auth,
            ..
        } | PluginServerState::Authenticating { .. }
    )
}
