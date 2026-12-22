// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use super::{ServerHttp, ServerHttpBase};

pub const SERVER_CONNECT_TIMEOUT_MS: u64 = 75_000;

/// 服务器连接后端尚未接入；接入前禁用提交并在表单内说明原因。
pub const SERVER_CONNECT_BACKEND_SUPPORTED: bool = false;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConnectMethod {
    Link,
    Password,
}

/// 编辑表单起始时保存的服务器快照。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerOriginal {
    pub url: String,
    pub display_name: Option<String>,
    pub password: Option<String>,
    pub unauthorized: bool,
}

/// 表单保存目标：连接页、新服务器或编辑中的服务器。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ServerConnectTarget {
    Connect { url: Option<String> },
    Add,
    Edit { original: ServerOriginal },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerConnectDraft {
    pub method: ConnectMethod,
    pub link: String,
    pub url: String,
    pub name: String,
    pub password: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServerConnectField {
    Link,
    Url,
    Name,
    Password,
}

impl ServerConnectField {
    pub(crate) fn id(self) -> &'static str {
        match self {
            Self::Link => "link",
            Self::Url => "url",
            Self::Name => "name",
            Self::Password => "password",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ServerConnectError {
    LinkInvalid,
    LinkLegacy,
    AddressInvalid,
    /// 已由配对兑换流程本地化的错误。
    Redeem {
        message: String,
    },
    Unauthorized,
    ConnectionFailed {
        url: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ServerSaveAction {
    Connect {
        http: ServerHttpBase,
    },
    Add {
        connection: ServerHttp,
    },
    Replace {
        original_url: String,
        connection: ServerHttp,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerConnectForm {
    pub attempt: u32,
    pub target: ServerConnectTarget,
    pub draft: ServerConnectDraft,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServerConnectStatus {
    Editing,
    Scanning,
    Submitting,
    Closed,
}

/// 关闭后保留草稿以便退出动画显示输入值，但不再响应任何事件。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ServerConnectState {
    Editing {
        form: ServerConnectForm,
        error: Option<ServerConnectError>,
    },
    Scanning {
        form: ServerConnectForm,
    },
    Submitting {
        form: ServerConnectForm,
        fallback_url: String,
    },
    Closed {
        form: ServerConnectForm,
    },
}

impl ServerConnectState {
    pub fn form(&self) -> &ServerConnectForm {
        match self {
            Self::Editing { form, .. }
            | Self::Scanning { form }
            | Self::Submitting { form, .. }
            | Self::Closed { form } => form,
        }
    }

    pub fn attempt(&self) -> u32 {
        self.form().attempt
    }

    pub fn draft(&self) -> &ServerConnectDraft {
        &self.form().draft
    }

    pub fn target(&self) -> &ServerConnectTarget {
        &self.form().target
    }

    pub fn status(&self) -> ServerConnectStatus {
        match self {
            Self::Editing { .. } => ServerConnectStatus::Editing,
            Self::Scanning { .. } => ServerConnectStatus::Scanning,
            Self::Submitting { .. } => ServerConnectStatus::Submitting,
            Self::Closed { .. } => ServerConnectStatus::Closed,
        }
    }

    pub fn error(&self) -> Option<&ServerConnectError> {
        match self {
            Self::Editing { error, .. } => error.as_ref(),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ServerConnectEvent {
    MethodChanged {
        method: ConnectMethod,
    },
    FieldChanged {
        field: ServerConnectField,
        value: String,
    },
    ScanStarted,
    ScanCancelled,
    ScanCompleted {
        link: String,
    },
    Submitted,
    SubmitSucceeded {
        attempt: u32,
        http: ServerHttpBase,
    },
    SubmitFailed {
        attempt: u32,
        error: ServerConnectError,
    },
    SubmitTimedOut {
        attempt: u32,
    },
    /// 注册表中的原始服务器现状；被移除后为 `None`。
    OriginalSynced {
        original: Option<ServerOriginal>,
    },
    Disposed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ServerConnectEffect {
    ConnectLink {
        attempt: u32,
        link: String,
        /// 配对令牌在所有地址上通用，重新登录时优先保留这个地址。
        preferred_url: Option<String>,
        fallback_url: String,
    },
    ConnectHttp {
        attempt: u32,
        http: ServerHttpBase,
    },
    TimerStart {
        attempt: u32,
        timeout_ms: u64,
    },
    TimerStop,
    Save {
        action: ServerSaveAction,
    },
    Close {
        saved: Option<ServerHttp>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerConnectTransition {
    pub state: ServerConnectState,
    pub effects: Vec<ServerConnectEffect>,
}

fn initial_draft(target: &ServerConnectTarget) -> ServerConnectDraft {
    match target {
        ServerConnectTarget::Edit { original } => ServerConnectDraft {
            method: if original.unauthorized {
                ConnectMethod::Link
            } else {
                ConnectMethod::Password
            },
            link: String::new(),
            url: original.url.clone(),
            name: original.display_name.clone().unwrap_or_default(),
            password: original.password.clone().unwrap_or_default(),
        },
        ServerConnectTarget::Connect { url } => ServerConnectDraft {
            method: ConnectMethod::Link,
            link: String::new(),
            url: url.clone().unwrap_or_default(),
            name: String::new(),
            password: String::new(),
        },
        ServerConnectTarget::Add => ServerConnectDraft {
            method: ConnectMethod::Link,
            link: String::new(),
            url: String::new(),
            name: String::new(),
            password: String::new(),
        },
    }
}

pub fn create_server_connect_state(target: ServerConnectTarget) -> ServerConnectState {
    ServerConnectState::Editing {
        form: ServerConnectForm {
            attempt: 0,
            draft: initial_draft(&target),
            target,
        },
        error: None,
    }
}
