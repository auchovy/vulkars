// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use super::tab::{same_session_tab, SessionTab, Tab};

// ---------------------------------------------------------------------------
// 预览状态机（对应 `tabs/preview-machine.ts`）
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum PreviewState {
    #[default]
    Idle,
    Previewing(SessionTab),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PreviewEvent {
    Open(SessionTab),
    Release,
    Activate(Tab),
    Keep(SessionTab),
    Route {
        session_id: String,
        parent_id: Option<String>,
    },
}

pub const INITIAL_PREVIEW_STATE: PreviewState = PreviewState::Idle;

pub fn current_preview(state: &PreviewState) -> Option<&SessionTab> {
    match state {
        PreviewState::Previewing(tab) => Some(tab),
        PreviewState::Idle => None,
    }
}

fn matches_session_preview(state: &PreviewState, tab: &SessionTab) -> bool {
    current_preview(state).is_some_and(|current| same_session_tab(current, tab))
}

pub fn matches_preview(state: &PreviewState, tab: &Tab) -> bool {
    match tab {
        Tab::Session(tab) => matches_session_preview(state, tab),
        Tab::Draft(_) => false,
    }
}

pub fn transition_preview(state: PreviewState, event: PreviewEvent) -> PreviewState {
    match event {
        PreviewEvent::Open(tab) => {
            if matches_session_preview(&state, &tab) {
                state
            } else {
                PreviewState::Previewing(tab)
            }
        }
        PreviewEvent::Release => {
            if matches!(state, PreviewState::Idle) {
                state
            } else {
                PreviewState::Idle
            }
        }
        PreviewEvent::Activate(tab) => {
            if matches!(state, PreviewState::Idle) {
                state
            } else if matches_preview(&state, &tab) {
                state
            } else {
                PreviewState::Idle
            }
        }
        PreviewEvent::Keep(tab) => {
            if matches!(state, PreviewState::Idle) {
                state
            } else if matches_session_preview(&state, &tab) {
                PreviewState::Idle
            } else {
                state
            }
        }
        PreviewEvent::Route {
            session_id,
            parent_id,
        } => {
            let PreviewState::Previewing(tab) = &state else {
                return state;
            };
            let same = session_id == tab.session_id;
            let route_session_id = if same { None } else { Some(session_id) };
            let route_parent_id = if same { None } else { parent_id };
            if tab.route_session_id == route_session_id && tab.route_parent_id == route_parent_id {
                return state;
            }
            let mut next = tab.clone();
            next.route_session_id = route_session_id;
            next.route_parent_id = route_parent_id;
            PreviewState::Previewing(next)
        }
    }
}
