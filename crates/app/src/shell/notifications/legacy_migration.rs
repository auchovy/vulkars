// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 旧版未读列表迁移状态机。

use std::collections::{BTreeMap, BTreeSet};

pub const LEGACY_MIGRATION_DELAY: u64 = 5_000;
pub const LEGACY_MIGRATION_RETRY_MAX_DELAY: u64 = 30_000;
pub const LEGACY_MIGRATION_RETRY_LIMIT: u32 = 3;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LegacyListItem {
    pub session: Option<String>,
    pub viewed: bool,
}

/// 旧版列表的未读携带信息：`started` 是本客户端首次发现列表的时间，
/// 之后才进入空闲的会话一律视为新会话。
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct LegacyCarry {
    pub unseen: BTreeSet<String>,
    pub started: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LegacyViewReport {
    pub session_id: String,
    pub idle: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LegacyMigrationState {
    Loading,
    Idle {
        carry: LegacyCarry,
        reported: BTreeMap<String, i64>,
        attempt: u64,
    },
    Migrating {
        carry: LegacyCarry,
        reported: BTreeMap<String, i64>,
        attempt: u64,
        failures: u32,
    },
    Done {
        reported: BTreeMap<String, i64>,
    },
    Disposed,
}

pub const INITIAL_LEGACY_MIGRATION_STATE: LegacyMigrationState =
    LegacyMigrationState::Loading;

impl LegacyMigrationState {
    pub fn reported(&self) -> Option<&BTreeMap<String, i64>> {
        match self {
            Self::Idle { reported, .. }
            | Self::Migrating { reported, .. }
            | Self::Done { reported } => Some(reported),
            Self::Loading | Self::Disposed => None,
        }
    }

    pub(super) fn carry(&self) -> Option<&LegacyCarry> {
        match self {
            Self::Idle { carry, .. } | Self::Migrating { carry, .. } => Some(carry),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LegacyMigrationEvent {
    Hydrated {
        list: Option<Vec<LegacyListItem>>,
        started: Option<i64>,
        now: i64,
        connected: bool,
    },
    ConnectionChanged {
        connected: bool,
    },
    SessionsReported {
        reports: Vec<LegacyViewReport>,
    },
    RunSucceeded {
        attempt: u64,
    },
    RunFailed {
        attempt: u64,
    },
    Disposed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LegacyMigrationEffect {
    PersistStarted { started: i64 },
    PersistRemove,
    Run { attempt: u64, delay_ms: u64 },
    RunCancel,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LegacyMigrationTransition {
    pub state: LegacyMigrationState,
    pub effects: Vec<LegacyMigrationEffect>,
}

/// 第 `failures` 次失败后的重试退避：5s 起倍增，封顶 30s。
pub fn legacy_retry_delay(failures: u32) -> u64 {
    let exponent = failures.saturating_sub(1).min(16);
    (LEGACY_MIGRATION_DELAY * (1u64 << exponent))
        .min(LEGACY_MIGRATION_RETRY_MAX_DELAY)
}

fn legacy_unchanged(state: LegacyMigrationState) -> LegacyMigrationTransition {
    LegacyMigrationTransition {
        state,
        effects: Vec::new(),
    }
}

fn migrate_legacy(
    state: &LegacyMigrationState,
    attempt: u64,
    failures: u32,
    delay_ms: u64,
) -> LegacyMigrationTransition {
    let (carry, reported) = match state {
        LegacyMigrationState::Idle { carry, reported, .. }
        | LegacyMigrationState::Migrating {
            carry, reported, ..
        } => (carry.clone(), reported.clone()),
        _ => return legacy_unchanged(state.clone()),
    };
    LegacyMigrationTransition {
        state: LegacyMigrationState::Migrating {
            carry,
            reported,
            attempt,
            failures,
        },
        effects: vec![LegacyMigrationEffect::Run {
            attempt,
            delay_ms,
        }],
    }
}

fn hydrate_legacy(
    list: Option<Vec<LegacyListItem>>,
    started: Option<i64>,
    now: i64,
    connected: bool,
) -> LegacyMigrationTransition {
    let Some(list) = list else {
        return LegacyMigrationTransition {
            state: LegacyMigrationState::Done {
                reported: BTreeMap::new(),
            },
            effects: Vec::new(),
        };
    };
    let resolved_started = started.unwrap_or(now);
    let unseen = list
        .into_iter()
        .filter(|item| !item.viewed)
        .filter_map(|item| item.session)
        .collect();
    let state = LegacyMigrationState::Idle {
        carry: LegacyCarry {
            unseen,
            started: resolved_started,
        },
        reported: BTreeMap::new(),
        attempt: 0,
    };
    let mut effects = Vec::new();
    if started.is_none() {
        effects.push(LegacyMigrationEffect::PersistStarted {
            started: resolved_started,
        });
    }
    if !connected {
        return LegacyMigrationTransition { state, effects };
    }
    let next = migrate_legacy(&state, 1, 0, LEGACY_MIGRATION_DELAY);
    effects.extend(next.effects);
    LegacyMigrationTransition {
        state: next.state,
        effects,
    }
}

pub fn transition_legacy_migration(
    state: LegacyMigrationState,
    event: LegacyMigrationEvent,
) -> LegacyMigrationTransition {
    if matches!(state, LegacyMigrationState::Disposed) {
        return legacy_unchanged(state);
    }
    if matches!(event, LegacyMigrationEvent::Disposed) {
        return LegacyMigrationTransition {
            state: LegacyMigrationState::Disposed,
            effects: if matches!(state, LegacyMigrationState::Migrating { .. }) {
                vec![LegacyMigrationEffect::RunCancel]
            } else {
                Vec::new()
            },
        };
    }

    if matches!(state, LegacyMigrationState::Loading) {
        return match event {
            LegacyMigrationEvent::Hydrated {
                list,
                started,
                now,
                connected,
            } => hydrate_legacy(list, started, now, connected),
            _ => legacy_unchanged(state),
        };
    }
    if matches!(event, LegacyMigrationEvent::Hydrated { .. }) {
        return legacy_unchanged(state);
    }

    if let LegacyMigrationEvent::SessionsReported { reports } = &event {
        let Some(existing) = state.reported() else {
            return legacy_unchanged(state);
        };
        let updates: Vec<&LegacyViewReport> = reports
            .iter()
            .filter(|report| {
                report.idle
                    > existing
                        .get(&report.session_id)
                        .copied()
                        .unwrap_or(i64::MIN)
            })
            .collect();
        if updates.is_empty() {
            return legacy_unchanged(state);
        }
        let mut reported = existing.clone();
        for report in updates {
            let next = report
                .idle
                .max(reported.get(&report.session_id).copied().unwrap_or(i64::MIN));
            reported.insert(report.session_id.clone(), next);
        }
        let next_state = match &state {
            LegacyMigrationState::Idle { carry, attempt, .. } => {
                LegacyMigrationState::Idle {
                    carry: carry.clone(),
                    reported,
                    attempt: *attempt,
                }
            }
            LegacyMigrationState::Migrating {
                carry,
                attempt,
                failures,
                ..
            } => LegacyMigrationState::Migrating {
                carry: carry.clone(),
                reported,
                attempt: *attempt,
                failures: *failures,
            },
            LegacyMigrationState::Done { .. } => {
                LegacyMigrationState::Done { reported }
            }
            _ => state.clone(),
        };
        return LegacyMigrationTransition {
            state: next_state,
            effects: Vec::new(),
        };
    }

    if matches!(state, LegacyMigrationState::Done { .. }) {
        return legacy_unchanged(state);
    }

    if let LegacyMigrationEvent::ConnectionChanged { connected } = &event {
        return match (&state, *connected) {
            (LegacyMigrationState::Idle { attempt, .. }, true) => {
                migrate_legacy(
                    &state,
                    *attempt + 1,
                    0,
                    LEGACY_MIGRATION_DELAY,
                )
            }
            (
                LegacyMigrationState::Migrating {
                    carry,
                    reported,
                    attempt,
                    ..
                },
                false,
            ) => LegacyMigrationTransition {
                state: LegacyMigrationState::Idle {
                    carry: carry.clone(),
                    reported: reported.clone(),
                    attempt: *attempt,
                },
                effects: vec![LegacyMigrationEffect::RunCancel],
            },
            _ => legacy_unchanged(state),
        };
    }

    let LegacyMigrationState::Migrating {
        carry,
        reported,
        attempt: current,
        failures,
    } = &state
    else {
        return legacy_unchanged(state);
    };
    match event {
        LegacyMigrationEvent::RunSucceeded { attempt } if attempt == *current => {
            LegacyMigrationTransition {
                state: LegacyMigrationState::Done {
                    reported: reported.clone(),
                },
                effects: vec![LegacyMigrationEffect::PersistRemove],
            }
        }
        LegacyMigrationEvent::RunFailed { attempt } if attempt == *current => {
            if *failures >= LEGACY_MIGRATION_RETRY_LIMIT {
                return LegacyMigrationTransition {
                    state: LegacyMigrationState::Idle {
                        carry: carry.clone(),
                        reported: reported.clone(),
                        attempt: *current,
                    },
                    effects: Vec::new(),
                };
            }
            let next_failures = *failures + 1;
            migrate_legacy(
                &state,
                *current + 1,
                next_failures,
                legacy_retry_delay(next_failures),
            )
        }
        _ => legacy_unchanged(state),
    }
}
