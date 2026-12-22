// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 服务器连接状态机、配对链接解析、mixed content 判定与连接对话框
//! （对应 `packages/app/src/servers/connect/*`）。

use crate::servers::registry::{ServerHttp, ServerHttpBase};

mod dialog;
mod error;
mod link;
mod machine;
mod state;
mod view;

pub use dialog::ServerConnectDialog;
pub use error::{
    ServerConnectErrorContext, ServerConnectSurface, format_server_connect_error,
    server_connect_error_field, server_connect_error_key,
};
pub use link::{
    PairingLink, bare_server_address, is_mixed_content, legacy_pairing_link, pairing_link,
};
pub use machine::transition_server_connect;
pub use state::{
    ConnectMethod, SERVER_CONNECT_BACKEND_SUPPORTED, SERVER_CONNECT_TIMEOUT_MS, ServerConnectDraft,
    ServerConnectEffect, ServerConnectError, ServerConnectEvent, ServerConnectField,
    ServerConnectForm, ServerConnectState, ServerConnectStatus, ServerConnectTarget,
    ServerConnectTransition, ServerOriginal, ServerSaveAction, create_server_connect_state,
};
pub use view::{ServerConnectView, select_server_connect_view};

/// 字段枚举到 ui 视觉字段标识的映射。
pub(crate) fn field_kind(field: ServerConnectField) -> crate::servers::view::connect::FieldKind {
    use crate::servers::view::connect::FieldKind;

    match field {
        ServerConnectField::Link => FieldKind::Link,
        ServerConnectField::Url => FieldKind::Url,
        ServerConnectField::Name => FieldKind::Name,
        ServerConnectField::Password => FieldKind::Password,
    }
}

/// ui 视觉字段标识回到字段枚举。
pub(crate) fn server_field(kind: crate::servers::view::connect::FieldKind) -> ServerConnectField {
    use crate::servers::view::connect::FieldKind;

    match kind {
        FieldKind::Link => ServerConnectField::Link,
        FieldKind::Url => ServerConnectField::Url,
        FieldKind::Name => ServerConnectField::Name,
        FieldKind::Password => ServerConnectField::Password,
    }
}
