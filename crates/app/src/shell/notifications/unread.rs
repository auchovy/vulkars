// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 未读选择器。

use super::legacy_migration::{LegacyMigrationState, LegacyViewReport};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct SessionTime {
    pub idle: Option<i64>,
    pub viewed: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnreadSession {
    pub id: String,
    pub time: SessionTime,
}

/// 服务器认为的未读：最新终态执行晚于任意客户端上次查看的时间。
pub fn is_session_unread(time: &SessionTime) -> bool {
    let Some(idle) = time.idle else {
        return false;
    };
    match time.viewed {
        None => true,
        Some(viewed) => idle > viewed,
    }
}

/// 本客户端当前是否把会话显示为未读；旧列表迁移完成前尊重旧列表。
pub fn select_session_unread(
    state: &LegacyMigrationState,
    session: Option<&UnreadSession>,
) -> bool {
    if matches!(
        state,
        LegacyMigrationState::Loading | LegacyMigrationState::Disposed
    ) {
        return false;
    }
    let Some(session) = session else {
        return false;
    };
    let Some(idle) = session.time.idle else {
        return false;
    };
    if !is_session_unread(&session.time) {
        return false;
    }
    let Some(reported) = state.reported() else {
        return false;
    };
    if idle <= reported.get(&session.id).copied().unwrap_or(i64::MIN) {
        return false;
    }
    if matches!(state, LegacyMigrationState::Done { .. }) {
        return true;
    }
    let Some(carry) = state.carry() else {
        return false;
    };
    carry.unseen.contains(&session.id) || idle > carry.started
}

/// 服务器未读但本客户端显示已读的会话，由旧列表携带信息补报。
pub fn select_legacy_hidden_reports(
    state: &LegacyMigrationState,
    sessions: &[UnreadSession],
) -> Vec<LegacyViewReport> {
    sessions
        .iter()
        .filter(|session| {
            session
                .time
                .idle
                .is_some_and(|_| is_session_unread(&session.time))
                && !select_session_unread(state, Some(session))
        })
        .filter_map(|session| {
            session.time.idle.map(|idle| LegacyViewReport {
                session_id: session.id.clone(),
                idle,
            })
        })
        .collect()
}
