// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use std::sync::atomic::{AtomicU64, Ordering};

use protocol::id::{CredentialId, FormId, MessageId, PermissionId, SessionId, TurnId};

static SEQUENCE: AtomicU64 = AtomicU64::new(1);

fn next(prefix: &str) -> String {
    let millis = crate::clock::now_millis();
    let sequence = SEQUENCE.fetch_add(1, Ordering::Relaxed);
    format!("{prefix}_{millis:x}{:x}{sequence:x}", std::process::id())
}

pub(crate) fn session_id() -> SessionId {
    SessionId::new(next("ses"))
}

pub(crate) fn message_id() -> MessageId {
    MessageId::new(next("msg"))
}

pub(crate) fn turn_id() -> TurnId {
    TurnId::new(next("trn"))
}

pub(crate) fn permission_id() -> PermissionId {
    PermissionId::new(next("per"))
}

pub(crate) fn permission_saved_id() -> String {
    next("psv")
}

pub(crate) fn event_id() -> String {
    next("evt")
}

pub(crate) fn credential_id() -> CredentialId {
    CredentialId::new(next("cred"))
}

pub(crate) fn form_id() -> FormId {
    FormId::new(next("frm"))
}

pub(crate) fn integration_attempt_id() -> String {
    next("con")
}
