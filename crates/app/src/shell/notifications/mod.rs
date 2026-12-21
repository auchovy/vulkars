// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 通知相关模型（对应 `packages/app/src/shell/notifications/` 的
//! `machine.ts`、`sound.ts`、`toast.tsx` 以及 `packages/ui` 的 toast）。
//!
//! 会话已读上报与旧版未读列表迁移都按显式状态机建模：转换是纯函数，
//! 返回新状态与副作用列表，定时器和网络 I/O 交给驱动层。

mod legacy_migration;
mod sound;
mod toast;
mod unread;
mod view_report;

pub use legacy_migration::{
    INITIAL_LEGACY_MIGRATION_STATE, LEGACY_MIGRATION_DELAY, LEGACY_MIGRATION_RETRY_LIMIT,
    LEGACY_MIGRATION_RETRY_MAX_DELAY, LegacyCarry, LegacyListItem, LegacyMigrationEffect,
    LegacyMigrationEvent, LegacyMigrationState, LegacyMigrationTransition, LegacyViewReport,
    legacy_retry_delay, transition_legacy_migration,
};
pub use sound::{SOUND_OPTIONS, SOUND_SERIES, SoundOption, SoundSeries};
pub use toast::{
    Toast, ToastAction, ToastActionVariant, ToastOptions, ToastQueue, ToastVariant,
};
pub use unread::{
    SessionTime, UnreadSession, is_session_unread, select_legacy_hidden_reports,
    select_session_unread,
};
pub use view_report::{
    INITIAL_VIEW_REPORT_STATE, VIEW_RETRY_DELAY, VIEW_RETRY_LIMIT, VIEW_RETRY_MAX_DELAY,
    ViewReportEffect, ViewReportEvent, ViewReportState, ViewReportTransition,
    transition_view_report, view_retry_delay,
};
