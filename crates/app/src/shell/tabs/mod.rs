// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 标签页模型（对应 `packages/app/src/shell/tabs/` 与
//! `state/session-tabs.ts`）。
//!
//! 这里只保留可单测的纯逻辑：会话内的标签条与分栏、预览/提升状态机、
//! 最近关闭标签页栈，以及标签的持久化与路由换算。

mod closed;
mod pane;
mod preview;
mod promotion;
mod tab;

pub use closed::{
    CLOSED_TAB_LIMIT, ClosedTab, NextTab, TabInfo, TakenClosedTab, list_closed_tabs,
    next_tab_after_close, push_closed_tab, remove_closed_tabs, take_closed_tab,
};
pub use pane::{
    SessionPane, SessionTabState, SessionTabs, close_session_tab, move_session_tab,
    open_session_tab, open_session_tab_with_launchers, place_session_tabs, preview_session_tab,
    preview_session_tab_with_launchers, session_pane_tab, session_tab_pane,
};
pub use preview::{
    INITIAL_PREVIEW_STATE, PreviewEvent, PreviewState, current_preview, matches_preview,
    transition_preview,
};
pub use promotion::{
    ComposerSnapshot, PendingSession, PromotionEntry, PromotionPhase, TabPromotionEffect,
    TabPromotionEvent, TabPromotionState, TabPromotionTransition, pending_promotion,
    promotion_holds_draft, runs_after_commit, transition_tab_promotion,
};
pub use tab::{
    DraftTab, McpSelection, SessionTab, Tab, draft_href, find_draft_tab, find_session_tab,
    session_has_open_tab, session_href, session_id_has_open_tab, session_tab_key, tab_href,
    tab_key, tab_matches_route,
};

#[allow(unused_imports)]
use std::collections::BTreeSet;
#[allow(unused_imports)]
use crate::navigation::Route;
