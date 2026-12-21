// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use super::tab::{DraftTab, SessionTab};

// ---------------------------------------------------------------------------
// 草稿提升状态机（对应 `tabs/promotion-machine.ts`）
// ---------------------------------------------------------------------------

/// 输入框快照。具体结构由输入框模块负责，这里按不透明 JSON 载荷保存，
/// 以便纯状态机在驱动层之间原样搬运。
pub type ComposerSnapshot = Value;

/// 等待转正为新会话的草稿快照。
#[derive(Clone, Debug, PartialEq)]
pub struct PendingSession {
    pub draft: DraftTab,
    pub composer: ComposerSnapshot,
}

/// 提升条目的阶段；`complete` 与 `rollback` 各自先抢占条目，只有一方能收尾。
#[derive(Clone, Debug, PartialEq)]
pub enum PromotionPhase {
    Preparing,
    Completing {
        target: ComposerSnapshot,
    },
    RollingBack {
        worktree: Option<String>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct PromotionEntry {
    pub attempt: u64,
    pub session: SessionTab,
    pub pending: PendingSession,
    pub phase: PromotionPhase,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TabPromotionState {
    Active {
        attempt: u64,
        entries: BTreeMap<String, PromotionEntry>,
    },
    Disposed,
}

impl Default for TabPromotionState {
    fn default() -> Self {
        Self::Active {
            attempt: 0,
            entries: BTreeMap::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum TabPromotionEvent {
    Prepare {
        key: String,
        session: SessionTab,
        pending: PendingSession,
    },
    CompleteStart {
        key: String,
        attempt: u64,
        target: ComposerSnapshot,
    },
    CompleteSettled {
        key: String,
        attempt: u64,
    },
    RollbackStart {
        key: String,
        attempt: u64,
        worktree: Option<String>,
    },
    /// `open` 表示回滚提交时待转正会话标签是否仍在标签条上。
    RollbackSettled {
        key: String,
        attempt: u64,
        open: bool,
    },
    /// 会话标签被永久移除（归档、删除或不可用），而不是用户关闭。
    Abandon {
        keys: Vec<String>,
    },
    AbandonServer {
        server: String,
    },
    KeepServers {
        servers: BTreeSet<String>,
    },
    Dispose,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TabPromotionEffect {
    ComposerTransfer {
        composer: ComposerSnapshot,
        target: ComposerSnapshot,
    },
    ComposerRecover {
        draft: DraftTab,
        composer: ComposerSnapshot,
    },
    TabRestore {
        key: String,
        session: SessionTab,
        draft: DraftTab,
    },
    SessionCleanup {
        key: String,
        session: SessionTab,
    },
    DraftDispose {
        draft: DraftTab,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct TabPromotionTransition {
    pub state: TabPromotionState,
    pub effects: Vec<TabPromotionEffect>,
}

/// 清理会话内存或持久化草稿要等移除屏幕的转换提交后再执行。
pub fn runs_after_commit(effect: &TabPromotionEffect) -> bool {
    matches!(
        effect,
        TabPromotionEffect::SessionCleanup { .. } | TabPromotionEffect::DraftDispose { .. }
    )
}

/// 正在替代被提升草稿显示的待转正会话。
pub fn pending_promotion<'a>(
    state: &'a TabPromotionState,
    key: &str,
) -> Option<&'a PendingSession> {
    match state {
        TabPromotionState::Active { entries, .. } => entries.get(key).map(|entry| &entry.pending),
        TabPromotionState::Disposed => None,
    }
}

/// 进行中的提升是否仍占着该草稿：草稿标签在会话导航提交前就离开标签条，
/// 这段时间草稿路由不能回落首页。
pub fn promotion_holds_draft(state: &TabPromotionState, draft_id: &str) -> bool {
    match state {
        TabPromotionState::Active { entries, .. } => entries
            .values()
            .any(|entry| entry.pending.draft.draft_id == draft_id),
        TabPromotionState::Disposed => false,
    }
}

fn promotion_unchanged(state: TabPromotionState) -> TabPromotionTransition {
    TabPromotionTransition {
        state,
        effects: Vec::new(),
    }
}

fn remove_promotions(state: &TabPromotionState, keys: &[String]) -> TabPromotionState {
    let TabPromotionState::Active { attempt, entries } = state else {
        return TabPromotionState::Disposed;
    };
    TabPromotionState::Active {
        attempt: *attempt,
        entries: entries
            .iter()
            .filter(|(key, _)| !keys.iter().any(|removed| removed == *key))
            .map(|(key, entry)| (key.clone(), entry.clone()))
            .collect(),
    }
}

fn abandon_promotions(
    state: TabPromotionState,
    matched: &[String],
) -> TabPromotionTransition {
    let TabPromotionState::Active { entries, .. } = &state else {
        return promotion_unchanged(state);
    };
    if matched.is_empty() {
        return promotion_unchanged(state);
    }
    let effects = matched
        .iter()
        .filter_map(|key| entries.get(key).map(|entry| (key, entry)))
        .flat_map(|(key, entry)| {
            [
                TabPromotionEffect::SessionCleanup {
                    key: key.clone(),
                    session: entry.session.clone(),
                },
                TabPromotionEffect::DraftDispose {
                    draft: entry.pending.draft.clone(),
                },
            ]
        })
        .collect();
    TabPromotionTransition {
        state: remove_promotions(&state, matched),
        effects,
    }
}

pub fn transition_tab_promotion(
    state: TabPromotionState,
    event: TabPromotionEvent,
) -> TabPromotionTransition {
    if matches!(state, TabPromotionState::Disposed) {
        return promotion_unchanged(state);
    }
    if matches!(event, TabPromotionEvent::Dispose) {
        return TabPromotionTransition {
            state: TabPromotionState::Disposed,
            effects: Vec::new(),
        };
    }
    if let TabPromotionEvent::Prepare {
        key,
        session,
        pending,
    } = event
    {
        let TabPromotionState::Active { attempt, entries } = state else {
            return promotion_unchanged(state);
        };
        let next_attempt = attempt + 1;
        let effects = entries
            .get(&key)
            .map(|previous| {
                vec![TabPromotionEffect::DraftDispose {
                    draft: previous.pending.draft.clone(),
                }]
            })
            .unwrap_or_default();
        let mut next_entries = entries;
        next_entries.insert(
            key,
            PromotionEntry {
                attempt: next_attempt,
                session,
                pending,
                phase: PromotionPhase::Preparing,
            },
        );
        return TabPromotionTransition {
            state: TabPromotionState::Active {
                attempt: next_attempt,
                entries: next_entries,
            },
            effects,
        };
    }

    match event {
        TabPromotionEvent::Abandon { keys } => {
            let matched = match &state {
                TabPromotionState::Active { entries, .. } => entries
                    .keys()
                    .filter(|key| keys.iter().any(|abandon| abandon == *key))
                    .cloned()
                    .collect::<Vec<_>>(),
                TabPromotionState::Disposed => Vec::new(),
            };
            return abandon_promotions(state, &matched);
        }
        TabPromotionEvent::AbandonServer { server } => {
            let matched = match &state {
                TabPromotionState::Active { entries, .. } => entries
                    .iter()
                    .filter(|(_, entry)| entry.session.server == server)
                    .map(|(key, _)| key.clone())
                    .collect::<Vec<_>>(),
                TabPromotionState::Disposed => Vec::new(),
            };
            return abandon_promotions(state, &matched);
        }
        TabPromotionEvent::KeepServers { servers } => {
            let matched = match &state {
                TabPromotionState::Active { entries, .. } => entries
                    .iter()
                    .filter(|(_, entry)| !servers.contains(&entry.session.server))
                    .map(|(key, _)| key.clone())
                    .collect::<Vec<_>>(),
                TabPromotionState::Disposed => Vec::new(),
            };
            return abandon_promotions(state, &matched);
        }
        _ => {}
    }

    let TabPromotionState::Active { attempt, entries } = state else {
        return promotion_unchanged(state);
    };
    let key = match &event {
        TabPromotionEvent::CompleteStart { key, .. }
        | TabPromotionEvent::CompleteSettled { key, .. }
        | TabPromotionEvent::RollbackStart { key, .. }
        | TabPromotionEvent::RollbackSettled { key, .. } => key.clone(),
        _ => return promotion_unchanged(TabPromotionState::Active { attempt, entries }),
    };
    let event_attempt = match &event {
        TabPromotionEvent::CompleteStart { attempt, .. }
        | TabPromotionEvent::CompleteSettled { attempt, .. }
        | TabPromotionEvent::RollbackStart { attempt, .. }
        | TabPromotionEvent::RollbackSettled { attempt, .. } => *attempt,
        _ => return promotion_unchanged(TabPromotionState::Active { attempt, entries }),
    };
    let Some(entry) = entries.get(&key).cloned() else {
        return promotion_unchanged(TabPromotionState::Active { attempt, entries });
    };
    if entry.attempt != event_attempt {
        return promotion_unchanged(TabPromotionState::Active { attempt, entries });
    }

    match event {
        TabPromotionEvent::CompleteStart {
            key,
            target,
            ..
        } => {
            if entry.phase != PromotionPhase::Preparing {
                return promotion_unchanged(TabPromotionState::Active { attempt, entries });
            }
            let mut next_entries = entries;
            next_entries.insert(
                key,
                PromotionEntry {
                    phase: PromotionPhase::Completing { target },
                    ..entry
                },
            );
            TabPromotionTransition {
                state: TabPromotionState::Active {
                    attempt,
                    entries: next_entries,
                },
                effects: Vec::new(),
            }
        }
        TabPromotionEvent::RollbackStart {
            key,
            worktree,
            ..
        } => {
            if entry.phase != PromotionPhase::Preparing {
                return promotion_unchanged(TabPromotionState::Active { attempt, entries });
            }
            let mut next_entries = entries;
            next_entries.insert(
                key,
                PromotionEntry {
                    phase: PromotionPhase::RollingBack { worktree },
                    ..entry
                },
            );
            TabPromotionTransition {
                state: TabPromotionState::Active {
                    attempt,
                    entries: next_entries,
                },
                effects: Vec::new(),
            }
        }
        TabPromotionEvent::CompleteSettled { .. } => {
            let PromotionPhase::Completing { target } = entry.phase else {
                return promotion_unchanged(TabPromotionState::Active { attempt, entries });
            };
            let effects = vec![
                TabPromotionEffect::ComposerTransfer {
                    composer: entry.pending.composer.clone(),
                    target,
                },
                TabPromotionEffect::DraftDispose {
                    draft: entry.pending.draft.clone(),
                },
            ];
            TabPromotionTransition {
                state: remove_promotions(
                    &TabPromotionState::Active {
                        attempt,
                        entries: entries.clone(),
                    },
                    &[key],
                ),
                effects,
            }
        }
        TabPromotionEvent::RollbackSettled { key, open, .. } => {
            let PromotionPhase::RollingBack { worktree } = entry.phase else {
                return promotion_unchanged(TabPromotionState::Active { attempt, entries });
            };
            let cleanup = TabPromotionEffect::SessionCleanup {
                key: key.clone(),
                session: entry.session.clone(),
            };
            let draft = entry.pending.draft.clone();
            let effects = if open {
                let restored = match worktree {
                    Some(worktree) => DraftTab {
                        worktree: Some(worktree),
                        branch: None,
                        ..draft.clone()
                    },
                    None => draft.clone(),
                };
                vec![
                    TabPromotionEffect::ComposerRecover {
                        draft: draft.clone(),
                        composer: entry.pending.composer.clone(),
                    },
                    TabPromotionEffect::TabRestore {
                        key: key.clone(),
                        session: entry.session.clone(),
                        draft: restored,
                    },
                    cleanup,
                ]
            } else {
                vec![
                    cleanup,
                    TabPromotionEffect::DraftDispose { draft },
                ]
            };
            TabPromotionTransition {
                state: remove_promotions(
                    &TabPromotionState::Active {
                        attempt,
                        entries: entries.clone(),
                    },
                    &[key],
                ),
                effects,
            }
        }
        _ => promotion_unchanged(TabPromotionState::Active { attempt, entries }),
    }
}
