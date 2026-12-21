// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 会话已读上报状态机。

pub const VIEW_RETRY_DELAY: u64 = 250;
pub const VIEW_RETRY_MAX_DELAY: u64 = 5_000;
pub const VIEW_RETRY_LIMIT: u32 = 6;

/// 单个根会话的 `session.view` 上报状态。`attempt` 标识一次请求，
/// 旧请求的结果不能结算新请求；`Reporting` 同时覆盖请求中与退避等待。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewReportState {
    Unreported {
        attempt: u64,
    },
    Reporting {
        idle: i64,
        attempt: u64,
        failures: u32,
    },
    Reported {
        idle: i64,
        attempt: u64,
    },
    Failed {
        idle: i64,
        attempt: u64,
    },
    Disposed,
}

pub const INITIAL_VIEW_REPORT_STATE: ViewReportState =
    ViewReportState::Unreported { attempt: 0 };

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ViewReportEvent {
    View { idle: i64 },
    ReportSucceeded { attempt: u64 },
    ReportFailed { attempt: u64, not_found: bool },
    Connected,
    Disposed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ViewReportEffect {
    Send {
        idle: i64,
        attempt: u64,
        delay_ms: u64,
    },
    SendCancel,
    Forget,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ViewReportTransition {
    pub state: ViewReportState,
    pub effects: Vec<ViewReportEffect>,
}

/// 第 `failures` 次失败后的重试退避：250ms 起倍增，封顶 5s。
pub fn view_retry_delay(failures: u32) -> u64 {
    let exponent = failures.saturating_sub(1).min(16);
    (VIEW_RETRY_DELAY * (1u64 << exponent)).min(VIEW_RETRY_MAX_DELAY)
}

fn view_report_unchanged(state: ViewReportState) -> ViewReportTransition {
    ViewReportTransition {
        state,
        effects: Vec::new(),
    }
}

fn start_view_report(state: ViewReportState, idle: i64) -> ViewReportTransition {
    let attempt = match state {
        ViewReportState::Unreported { attempt }
        | ViewReportState::Reporting { attempt, .. }
        | ViewReportState::Reported { attempt, .. }
        | ViewReportState::Failed { attempt, .. } => attempt + 1,
        ViewReportState::Disposed => return view_report_unchanged(state),
    };
    let send = ViewReportEffect::Send {
        idle,
        attempt,
        delay_ms: 0,
    };
    ViewReportTransition {
        state: ViewReportState::Reporting {
            idle,
            attempt,
            failures: 0,
        },
        effects: if matches!(state, ViewReportState::Reporting { .. }) {
            vec![ViewReportEffect::SendCancel, send]
        } else {
            vec![send]
        },
    }
}

pub fn transition_view_report(
    state: ViewReportState,
    event: ViewReportEvent,
) -> ViewReportTransition {
    if matches!(state, ViewReportState::Disposed) {
        return view_report_unchanged(state);
    }
    if matches!(event, ViewReportEvent::Disposed) {
        return ViewReportTransition {
            state: ViewReportState::Disposed,
            effects: if matches!(state, ViewReportState::Reporting { .. }) {
                vec![ViewReportEffect::SendCancel]
            } else {
                Vec::new()
            },
        };
    }

    match event {
        ViewReportEvent::View { idle } => {
            if let ViewReportState::Reporting { idle: current, .. }
            | ViewReportState::Reported { idle: current, .. } = state
            {
                if idle <= current {
                    return view_report_unchanged(state);
                }
            }
            let next_idle = match state {
                ViewReportState::Failed { idle: current, .. } => current.max(idle),
                _ => idle,
            };
            start_view_report(state, next_idle)
        }
        ViewReportEvent::Connected => match state {
            ViewReportState::Failed { idle, .. } => start_view_report(state, idle),
            _ => view_report_unchanged(state),
        },
        ViewReportEvent::ReportSucceeded { attempt } => match state {
            ViewReportState::Reporting {
                idle,
                attempt: current,
                ..
            } if current == attempt => ViewReportTransition {
                state: ViewReportState::Reported {
                    idle,
                    attempt: current,
                },
                effects: Vec::new(),
            },
            _ => view_report_unchanged(state),
        },
        ViewReportEvent::ReportFailed { attempt, not_found } => match state {
            ViewReportState::Reporting {
                idle,
                attempt: current,
                failures,
            } if current == attempt => {
                if not_found {
                    return ViewReportTransition {
                        state: ViewReportState::Unreported { attempt: current },
                        effects: vec![ViewReportEffect::Forget],
                    };
                }
                if failures >= VIEW_RETRY_LIMIT {
                    return ViewReportTransition {
                        state: ViewReportState::Failed {
                            idle,
                            attempt: current,
                        },
                        effects: Vec::new(),
                    };
                }
                let next_failures = failures + 1;
                ViewReportTransition {
                    state: ViewReportState::Reporting {
                        idle,
                        attempt: current,
                        failures: next_failures,
                    },
                    effects: vec![ViewReportEffect::Send {
                        idle,
                        attempt: current,
                        delay_ms: view_retry_delay(next_failures),
                    }],
                }
            }
            _ => view_report_unchanged(state),
        },
        ViewReportEvent::Disposed => view_report_unchanged(state),
    }
}
