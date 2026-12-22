// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use super::model::{
    FormAnswer, FormFieldKind, IntegrationMethod, MethodKind, ProviderCatalog,
    provider_form_defaults,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OAuthMode {
    Auto,
    Code,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuthorizationTime {
    pub created: i64,
    pub expires: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProviderAuthorization {
    pub attempt_id: String,
    pub url: String,
    pub instructions: String,
    pub mode: OAuthMode,
    pub time: Option<AuthorizationTime>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandAttempt {
    pub attempt_id: String,
    pub time: Option<AuthorizationTime>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignInKind {
    Key,
    Browser,
    Code,
    Command,
    External,
}

/// 已选方法产生的登录状态，决定对话框的视图。
#[derive(Clone, Debug, PartialEq)]
pub enum ProviderSignIn {
    Key {
        method: IntegrationMethod,
    },
    Browser {
        method: IntegrationMethod,
        authorization: ProviderAuthorization,
        browser_failed: bool,
    },
    Code {
        method: IntegrationMethod,
        authorization: ProviderAuthorization,
    },
    Command {
        method: IntegrationMethod,
        command: CommandAttempt,
        output: String,
    },
    External {
        method: IntegrationMethod,
    },
}

impl From<protocol::integration::IntegrationAttempt> for ProviderAuthorization {
    fn from(attempt: protocol::integration::IntegrationAttempt) -> Self {
        Self {
            attempt_id: attempt.attempt_id,
            url: attempt.url,
            instructions: attempt.instructions,
            mode: match attempt.mode {
                protocol::integration::OAuthMode::Auto => OAuthMode::Auto,
                protocol::integration::OAuthMode::Code => OAuthMode::Code,
            },
            time: Some(AuthorizationTime {
                created: attempt.time.created as i64,
                expires: attempt.time.expires as i64,
            }),
        }
    }
}

impl From<protocol::integration::IntegrationCommandAttempt> for CommandAttempt {
    fn from(attempt: protocol::integration::IntegrationCommandAttempt) -> Self {
        Self {
            attempt_id: attempt.attempt_id,
            time: Some(AuthorizationTime {
                created: attempt.time.created as i64,
                expires: attempt.time.expires as i64,
            }),
        }
    }
}

impl ProviderSignIn {
    pub fn kind(&self) -> SignInKind {
        match self {
            Self::Key { .. } => SignInKind::Key,
            Self::Browser { .. } => SignInKind::Browser,
            Self::Code { .. } => SignInKind::Code,
            Self::Command { .. } => SignInKind::Command,
            Self::External { .. } => SignInKind::External,
        }
    }

    pub fn method(&self) -> &IntegrationMethod {
        match self {
            Self::Key { method }
            | Self::Browser { method, .. }
            | Self::Code { method, .. }
            | Self::Command { method, .. }
            | Self::External { method } => method,
        }
    }

    pub fn authorization(&self) -> Option<&ProviderAuthorization> {
        match self {
            Self::Browser { authorization, .. } | Self::Code { authorization, .. } => {
                Some(authorization)
            }
            _ => None,
        }
    }

    pub fn command(&self) -> Option<&CommandAttempt> {
        match self {
            Self::Command { command, .. } => Some(command),
            _ => None,
        }
    }

    pub fn browser_failed(&self) -> bool {
        matches!(
            self,
            Self::Browser {
                browser_failed: true,
                ..
            }
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EntryError {
    Required,
    Rejected { message: String },
}

#[derive(Clone, Debug, PartialEq)]
pub enum ProviderRetry {
    Start,
    Poll { sign_in: ProviderSignIn },
    Refresh { sign_in: ProviderSignIn },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Selection {
    pub attempt: u32,
    pub catalog: ProviderCatalog,
    pub method_index: usize,
    pub answer: Option<FormAnswer>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProviderConnectStatus {
    Loading,
    Choosing,
    Form,
    Starting,
    Entering,
    Submitting,
    Waiting,
    Refreshing,
    Connected,
    Failed,
    Disposed,
}

impl ProviderConnectStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Loading => "loading",
            Self::Choosing => "choosing",
            Self::Form => "form",
            Self::Starting => "starting",
            Self::Entering => "entering",
            Self::Submitting => "submitting",
            Self::Waiting => "waiting",
            Self::Refreshing => "refreshing",
            Self::Connected => "connected",
            Self::Failed => "failed",
            Self::Disposed => "disposed",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum ProviderConnectState {
    Loading {
        attempt: u32,
    },
    Choosing {
        attempt: u32,
        catalog: ProviderCatalog,
    },
    Form {
        selection: Selection,
    },
    Starting {
        selection: Selection,
    },
    Entering {
        selection: Selection,
        sign_in: ProviderSignIn,
        error: Option<EntryError>,
    },
    Submitting {
        selection: Selection,
        sign_in: ProviderSignIn,
    },
    Waiting {
        selection: Selection,
        sign_in: ProviderSignIn,
    },
    Refreshing {
        selection: Selection,
        sign_in: ProviderSignIn,
    },
    Connected {
        selection: Selection,
        sign_in: ProviderSignIn,
    },
    Failed {
        selection: Selection,
        error: String,
        retry: ProviderRetry,
    },
    Disposed,
}

impl ProviderConnectState {
    pub fn status(&self) -> ProviderConnectStatus {
        match self {
            Self::Loading { .. } => ProviderConnectStatus::Loading,
            Self::Choosing { .. } => ProviderConnectStatus::Choosing,
            Self::Form { .. } => ProviderConnectStatus::Form,
            Self::Starting { .. } => ProviderConnectStatus::Starting,
            Self::Entering { .. } => ProviderConnectStatus::Entering,
            Self::Submitting { .. } => ProviderConnectStatus::Submitting,
            Self::Waiting { .. } => ProviderConnectStatus::Waiting,
            Self::Refreshing { .. } => ProviderConnectStatus::Refreshing,
            Self::Connected { .. } => ProviderConnectStatus::Connected,
            Self::Failed { .. } => ProviderConnectStatus::Failed,
            Self::Disposed => ProviderConnectStatus::Disposed,
        }
    }

    fn attempt(&self) -> u32 {
        match self {
            Self::Loading { attempt } | Self::Choosing { attempt, .. } => *attempt,
            Self::Form { selection }
            | Self::Starting { selection }
            | Self::Entering { selection, .. }
            | Self::Submitting { selection, .. }
            | Self::Waiting { selection, .. }
            | Self::Refreshing { selection, .. }
            | Self::Connected { selection, .. }
            | Self::Failed { selection, .. } => selection.attempt,
            Self::Disposed => 0,
        }
    }

    pub(super) fn selection(&self) -> Option<&Selection> {
        match self {
            Self::Form { selection }
            | Self::Starting { selection }
            | Self::Entering { selection, .. }
            | Self::Submitting { selection, .. }
            | Self::Waiting { selection, .. }
            | Self::Refreshing { selection, .. }
            | Self::Connected { selection, .. }
            | Self::Failed { selection, .. } => Some(selection),
            Self::Loading { .. } | Self::Choosing { .. } | Self::Disposed => None,
        }
    }

    pub(super) fn catalog(&self) -> Option<&ProviderCatalog> {
        match self {
            Self::Choosing { catalog, .. } => Some(catalog),
            _ => self.selection().map(|selection| &selection.catalog),
        }
    }

    pub(super) fn sign_in(&self) -> Option<&ProviderSignIn> {
        match self {
            Self::Entering { sign_in, .. }
            | Self::Submitting { sign_in, .. }
            | Self::Waiting { sign_in, .. }
            | Self::Refreshing { sign_in, .. }
            | Self::Connected { sign_in, .. } => Some(sign_in),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum ProviderPollOutcome {
    Pending { output: Option<String> },
    Complete,
    Failed { error: String },
    Unreachable { error: String },
}

impl ProviderPollOutcome {
    fn error(&self) -> String {
        match self {
            Self::Failed { error } | Self::Unreachable { error } => error.clone(),
            _ => String::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum ProviderConnectEvent {
    IntegrationLoaded {
        attempt: u32,
        catalog: ProviderCatalog,
        manual: bool,
    },
    MethodSelected {
        index: usize,
    },
    FormSubmitted {
        answer: FormAnswer,
    },
    EntrySubmitted {
        value: String,
    },
    OauthStarted {
        attempt: u32,
        authorization: ProviderAuthorization,
    },
    CommandStarted {
        attempt: u32,
        command: CommandAttempt,
    },
    ExternalSaved {
        attempt: u32,
    },
    StartFailed {
        attempt: u32,
        error: String,
    },
    BrowserOpen,
    BrowserOpened {
        attempt_id: String,
        opened: bool,
    },
    Polled {
        attempt: u32,
        outcome: ProviderPollOutcome,
    },
    SubmitSucceeded {
        attempt: u32,
    },
    SubmitFailed {
        attempt: u32,
        error: String,
    },
    RefreshSucceeded {
        attempt: u32,
    },
    RefreshFailed {
        attempt: u32,
        error: String,
    },
    Retry,
    Refresh,
    Back,
    Disposed,
}

fn event_attempt(event: &ProviderConnectEvent) -> Option<u32> {
    match event {
        ProviderConnectEvent::IntegrationLoaded { attempt, .. }
        | ProviderConnectEvent::OauthStarted { attempt, .. }
        | ProviderConnectEvent::CommandStarted { attempt, .. }
        | ProviderConnectEvent::ExternalSaved { attempt }
        | ProviderConnectEvent::StartFailed { attempt, .. }
        | ProviderConnectEvent::Polled { attempt, .. }
        | ProviderConnectEvent::SubmitSucceeded { attempt }
        | ProviderConnectEvent::SubmitFailed { attempt, .. }
        | ProviderConnectEvent::RefreshSucceeded { attempt }
        | ProviderConnectEvent::RefreshFailed { attempt, .. } => Some(*attempt),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CancelTarget {
    Oauth,
    Command,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ProviderConnectEffect {
    Load {
        attempt: u32,
    },
    Start {
        attempt: u32,
        method: IntegrationMethod,
        answer: Option<FormAnswer>,
    },
    OpenBrowser {
        attempt_id: String,
        url: String,
    },
    Poll {
        attempt: u32,
        sign_in: ProviderSignIn,
        delay: bool,
    },
    PollStop,
    Cancel {
        target: CancelTarget,
        attempt_id: String,
    },
    Submit {
        attempt: u32,
        sign_in: ProviderSignIn,
        value: String,
        answer: Option<FormAnswer>,
    },
    Refresh {
        attempt: u32,
        method: IntegrationMethod,
    },
    Sync,
    Complete {
        method: IntegrationMethod,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct ProviderConnectTransition {
    pub state: ProviderConnectState,
    pub effects: Vec<ProviderConnectEffect>,
}

pub fn start_provider_connect() -> ProviderConnectTransition {
    ProviderConnectTransition {
        state: ProviderConnectState::Loading { attempt: 0 },
        effects: vec![ProviderConnectEffect::Load { attempt: 0 }],
    }
}

fn unchanged(
    state: ProviderConnectState,
    effects: Vec<ProviderConnectEffect>,
) -> ProviderConnectTransition {
    ProviderConnectTransition { state, effects }
}

fn selection_at(selection: &Selection, attempt: u32) -> Selection {
    Selection {
        attempt,
        catalog: selection.catalog.clone(),
        method_index: selection.method_index,
        answer: selection.answer.clone(),
    }
}

fn started_here(state: &ProviderConnectState, attempt: u32, kind: MethodKind) -> bool {
    matches!(
        state,
        ProviderConnectState::Starting { selection }
            if selection.attempt == attempt
                && selection
                    .catalog
                    .methods
                    .get(selection.method_index)
                    .is_some_and(|method| method.kind == kind)
    )
}

fn saved_elsewhere(state: &ProviderConnectState, event: &ProviderConnectEvent) -> bool {
    match event {
        ProviderConnectEvent::SubmitSucceeded { attempt } => {
            state.status() != ProviderConnectStatus::Submitting || state.attempt() != *attempt
        }
        ProviderConnectEvent::ExternalSaved { attempt } => {
            !started_here(state, *attempt, MethodKind::External)
        }
        ProviderConnectEvent::Polled {
            attempt,
            outcome: ProviderPollOutcome::Complete,
        } => state.status() != ProviderConnectStatus::Waiting || state.attempt() != *attempt,
        _ => false,
    }
}

fn cleanup(state: &ProviderConnectState) -> Vec<ProviderConnectEffect> {
    let sign_in = match state {
        ProviderConnectState::Failed {
            retry: ProviderRetry::Poll { sign_in },
            ..
        } => Some(sign_in),
        ProviderConnectState::Waiting { sign_in, .. }
        | ProviderConnectState::Entering { sign_in, .. }
        | ProviderConnectState::Submitting { sign_in, .. } => Some(sign_in),
        _ => None,
    };
    let mut effects = Vec::new();

    if matches!(state, ProviderConnectState::Waiting { .. }) {
        effects.push(ProviderConnectEffect::PollStop);
    }

    if let Some(sign_in) = sign_in {
        match sign_in {
            ProviderSignIn::Browser { authorization, .. }
            | ProviderSignIn::Code { authorization, .. } => {
                effects.push(ProviderConnectEffect::Cancel {
                    target: CancelTarget::Oauth,
                    attempt_id: authorization.attempt_id.clone(),
                });
            }
            ProviderSignIn::Command { command, .. } => {
                effects.push(ProviderConnectEffect::Cancel {
                    target: CancelTarget::Command,
                    attempt_id: command.attempt_id.clone(),
                });
            }
            _ => {}
        }
    }

    effects
}

fn select(
    catalog: ProviderCatalog,
    method_index: usize,
    attempt: u32,
    answer: Option<FormAnswer>,
) -> ProviderConnectTransition {
    let Some(method) = catalog.methods.get(method_index).cloned() else {
        return unchanged(
            ProviderConnectState::Choosing { attempt, catalog },
            Vec::new(),
        );
    };
    let form = if method.kind == MethodKind::Command {
        None
    } else {
        method.form.as_deref()
    };

    if answer.is_none()
        && form.is_some_and(|fields| {
            fields
                .iter()
                .any(|field| field.kind == FormFieldKind::External || !field.hidden)
        })
    {
        return unchanged(
            ProviderConnectState::Form {
                selection: Selection {
                    attempt,
                    catalog,
                    method_index,
                    answer: None,
                },
            },
            Vec::new(),
        );
    }

    let mut merged = provider_form_defaults(form);

    if let Some(answer) = answer {
        for (key, value) in answer {
            merged.insert(key, value);
        }
    }

    let answer = if merged.is_empty() {
        None
    } else {
        Some(merged)
    };
    let selection = Selection {
        attempt,
        catalog,
        method_index,
        answer,
    };

    if method.kind == MethodKind::Key {
        return unchanged(
            ProviderConnectState::Entering {
                selection,
                sign_in: ProviderSignIn::Key { method },
                error: None,
            },
            Vec::new(),
        );
    }

    let effect_answer = selection.answer.clone();

    ProviderConnectTransition {
        state: ProviderConnectState::Starting { selection },
        effects: vec![ProviderConnectEffect::Start {
            attempt,
            method,
            answer: effect_answer,
        }],
    }
}

fn poll(state: &ProviderConnectState, sign_in: ProviderSignIn) -> ProviderConnectTransition {
    let Some(selection) = state.selection() else {
        return unchanged(state.clone(), Vec::new());
    };
    let attempt = if state.status() == ProviderConnectStatus::Starting {
        selection.attempt
    } else {
        selection.attempt + 1
    };
    let next_selection = selection_at(selection, attempt);

    ProviderConnectTransition {
        state: ProviderConnectState::Waiting {
            selection: next_selection,
            sign_in: sign_in.clone(),
        },
        effects: vec![ProviderConnectEffect::Poll {
            attempt,
            sign_in,
            delay: false,
        }],
    }
}

fn refresh(state: &ProviderConnectState, sign_in: ProviderSignIn) -> ProviderConnectTransition {
    let Some(selection) = state.selection() else {
        return unchanged(state.clone(), Vec::new());
    };
    let attempt = selection.attempt + 1;
    let method = sign_in.method().clone();

    ProviderConnectTransition {
        state: ProviderConnectState::Refreshing {
            selection: selection_at(selection, attempt),
            sign_in,
        },
        effects: vec![ProviderConnectEffect::Refresh { attempt, method }],
    }
}

fn started(state: &ProviderConnectState, event: ProviderConnectEvent) -> ProviderConnectTransition {
    let Some(selection) = state.selection() else {
        return unchanged(state.clone(), Vec::new());
    };
    let Some(method) = selection
        .catalog
        .methods
        .get(selection.method_index)
        .cloned()
    else {
        return unchanged(state.clone(), Vec::new());
    };

    match event {
        ProviderConnectEvent::StartFailed { error, .. } => unchanged(
            ProviderConnectState::Failed {
                selection: selection_at(selection, selection.attempt),
                error,
                retry: ProviderRetry::Start,
            },
            Vec::new(),
        ),
        ProviderConnectEvent::ExternalSaved { .. } if method.kind == MethodKind::External => {
            refresh(
                state,
                ProviderSignIn::External {
                    method: method.clone(),
                },
            )
        }
        ProviderConnectEvent::CommandStarted { command, .. }
            if method.kind == MethodKind::Command =>
        {
            poll(
                state,
                ProviderSignIn::Command {
                    method,
                    command,
                    output: String::new(),
                },
            )
        }
        ProviderConnectEvent::OauthStarted { authorization, .. }
            if method.kind == MethodKind::OAuth =>
        {
            let open = ProviderConnectEffect::OpenBrowser {
                attempt_id: authorization.attempt_id.clone(),
                url: authorization.url.clone(),
            };

            if authorization.mode == OAuthMode::Code {
                return ProviderConnectTransition {
                    state: ProviderConnectState::Entering {
                        selection: selection_at(selection, selection.attempt),
                        sign_in: ProviderSignIn::Code {
                            method,
                            authorization,
                        },
                        error: None,
                    },
                    effects: vec![open],
                };
            }

            let next = poll(
                state,
                ProviderSignIn::Browser {
                    method,
                    authorization,
                    browser_failed: false,
                },
            );
            let mut effects = vec![open];
            effects.extend(next.effects);

            ProviderConnectTransition {
                state: next.state,
                effects,
            }
        }
        _ => unchanged(state.clone(), Vec::new()),
    }
}

fn polled(state: &ProviderConnectState, event: ProviderConnectEvent) -> ProviderConnectTransition {
    let ProviderConnectState::Waiting { selection, sign_in } = state else {
        return unchanged(state.clone(), Vec::new());
    };

    let ProviderConnectEvent::Polled { outcome, .. } = event else {
        return unchanged(state.clone(), Vec::new());
    };

    match outcome {
        ProviderPollOutcome::Complete => refresh(state, sign_in.clone()),
        ProviderPollOutcome::Pending { output } => {
            let next_sign_in = match sign_in {
                ProviderSignIn::Command {
                    method, command, ..
                } => ProviderSignIn::Command {
                    method: method.clone(),
                    command: command.clone(),
                    output: output.unwrap_or_default(),
                },
                _ => sign_in.clone(),
            };
            let attempt = selection.attempt;

            ProviderConnectTransition {
                state: ProviderConnectState::Waiting {
                    selection: selection.clone(),
                    sign_in: next_sign_in.clone(),
                },
                effects: vec![ProviderConnectEffect::Poll {
                    attempt,
                    sign_in: next_sign_in,
                    delay: true,
                }],
            }
        }
        outcome
        @ (ProviderPollOutcome::Failed { .. } | ProviderPollOutcome::Unreachable { .. }) => {
            let retry = if matches!(outcome, ProviderPollOutcome::Unreachable { .. })
                && sign_in.kind() == SignInKind::Browser
            {
                ProviderRetry::Poll {
                    sign_in: sign_in.clone(),
                }
            } else {
                ProviderRetry::Start
            };

            unchanged(
                ProviderConnectState::Failed {
                    selection: selection_at(selection, selection.attempt),
                    error: outcome.error(),
                    retry,
                },
                Vec::new(),
            )
        }
    }
}

pub fn transition_provider_connect(
    state: &ProviderConnectState,
    event: ProviderConnectEvent,
) -> ProviderConnectTransition {
    // 对话框已经离开原步骤后才到达的服务端登录尝试需要立刻取消。
    if let ProviderConnectEvent::OauthStarted {
        attempt,
        authorization,
    } = &event
    {
        if !started_here(state, *attempt, MethodKind::OAuth) {
            return unchanged(
                state.clone(),
                vec![ProviderConnectEffect::Cancel {
                    target: CancelTarget::Oauth,
                    attempt_id: authorization.attempt_id.clone(),
                }],
            );
        }
    }

    if let ProviderConnectEvent::CommandStarted { attempt, command } = &event {
        if !started_here(state, *attempt, MethodKind::Command) {
            return unchanged(
                state.clone(),
                vec![ProviderConnectEffect::Cancel {
                    target: CancelTarget::Command,
                    attempt_id: command.attempt_id.clone(),
                }],
            );
        }
    }

    // Back 不会撤销服务端已经受理的请求：迟到的成功只刷新目录，不改变对话框。
    if saved_elsewhere(state, &event) {
        return unchanged(state.clone(), vec![ProviderConnectEffect::Sync]);
    }

    if matches!(state, ProviderConnectState::Disposed) {
        return unchanged(state.clone(), Vec::new());
    }

    if matches!(event, ProviderConnectEvent::Disposed) {
        return ProviderConnectTransition {
            state: ProviderConnectState::Disposed,
            effects: cleanup(state),
        };
    }

    if let Some(attempt) = event_attempt(&event) {
        if attempt != state.attempt() {
            return unchanged(state.clone(), Vec::new());
        }
    }

    if let ProviderConnectState::Loading { attempt } = state {
        return match event {
            ProviderConnectEvent::IntegrationLoaded {
                catalog, manual, ..
            } => {
                if !manual && catalog.methods.len() == 1 {
                    select(catalog, 0, attempt + 1, None)
                } else {
                    unchanged(
                        ProviderConnectState::Choosing {
                            attempt: *attempt,
                            catalog,
                        },
                        Vec::new(),
                    )
                }
            }
            _ => unchanged(state.clone(), Vec::new()),
        };
    }

    if let ProviderConnectEvent::MethodSelected { index } = event {
        let Some(catalog) = state.catalog() else {
            return unchanged(state.clone(), Vec::new());
        };

        if catalog.methods.get(index).is_none() {
            return unchanged(state.clone(), Vec::new());
        }

        let next = select(catalog.clone(), index, state.attempt() + 1, None);
        let mut effects = cleanup(state);
        effects.extend(next.effects);

        return ProviderConnectTransition {
            state: next.state,
            effects,
        };
    }

    if matches!(state, ProviderConnectState::Choosing { .. }) {
        return unchanged(state.clone(), Vec::new());
    }

    if matches!(event, ProviderConnectEvent::Back) {
        let Some(catalog) = state.catalog() else {
            return unchanged(state.clone(), Vec::new());
        };

        return ProviderConnectTransition {
            state: ProviderConnectState::Choosing {
                attempt: state.attempt() + 1,
                catalog: catalog.clone(),
            },
            effects: cleanup(state),
        };
    }

    if matches!(event, ProviderConnectEvent::BrowserOpen) {
        let sign_in = state.sign_in();

        if !matches!(
            sign_in,
            Some(ProviderSignIn::Browser { .. } | ProviderSignIn::Code { .. })
        ) {
            return unchanged(state.clone(), Vec::new());
        }

        let Some(authorization) = sign_in.and_then(ProviderSignIn::authorization) else {
            return unchanged(state.clone(), Vec::new());
        };

        return unchanged(
            state.clone(),
            vec![ProviderConnectEffect::OpenBrowser {
                attempt_id: authorization.attempt_id.clone(),
                url: authorization.url.clone(),
            }],
        );
    }

    if let ProviderConnectEvent::BrowserOpened { attempt_id, opened } = &event {
        let updated = match state {
            ProviderConnectState::Waiting {
                selection,
                sign_in:
                    ProviderSignIn::Browser {
                        method,
                        authorization,
                        ..
                    },
            }
            | ProviderConnectState::Refreshing {
                selection,
                sign_in:
                    ProviderSignIn::Browser {
                        method,
                        authorization,
                        ..
                    },
            }
            | ProviderConnectState::Connected {
                selection,
                sign_in:
                    ProviderSignIn::Browser {
                        method,
                        authorization,
                        ..
                    },
            } if authorization.attempt_id == *attempt_id => {
                let next_sign_in = ProviderSignIn::Browser {
                    method: method.clone(),
                    authorization: authorization.clone(),
                    browser_failed: !opened,
                };

                match state {
                    ProviderConnectState::Waiting { .. } => ProviderConnectState::Waiting {
                        selection: selection.clone(),
                        sign_in: next_sign_in,
                    },
                    ProviderConnectState::Refreshing { .. } => ProviderConnectState::Refreshing {
                        selection: selection.clone(),
                        sign_in: next_sign_in,
                    },
                    ProviderConnectState::Connected { .. } => ProviderConnectState::Connected {
                        selection: selection.clone(),
                        sign_in: next_sign_in,
                    },
                    _ => state.clone(),
                }
            }
            _ => state.clone(),
        };

        return unchanged(updated, Vec::new());
    }

    if let ProviderConnectState::Form { selection } = state {
        return match event {
            ProviderConnectEvent::FormSubmitted { answer } => select(
                selection.catalog.clone(),
                selection.method_index,
                selection.attempt + 1,
                Some(answer),
            ),
            _ => unchanged(state.clone(), Vec::new()),
        };
    }

    if matches!(state, ProviderConnectState::Starting { .. }) {
        return started(state, event);
    }

    if let ProviderConnectState::Entering {
        selection, sign_in, ..
    } = state
    {
        let ProviderConnectEvent::EntrySubmitted { value } = event else {
            return unchanged(state.clone(), Vec::new());
        };

        if value.trim().is_empty() {
            return unchanged(
                ProviderConnectState::Entering {
                    selection: selection.clone(),
                    sign_in: sign_in.clone(),
                    error: Some(EntryError::Required),
                },
                Vec::new(),
            );
        }

        let attempt = selection.attempt + 1;

        return ProviderConnectTransition {
            state: ProviderConnectState::Submitting {
                selection: selection_at(selection, attempt),
                sign_in: sign_in.clone(),
            },
            effects: vec![ProviderConnectEffect::Submit {
                attempt,
                sign_in: sign_in.clone(),
                value,
                answer: selection.answer.clone(),
            }],
        };
    }

    if let ProviderConnectState::Submitting { selection, sign_in } = state {
        return match event {
            ProviderConnectEvent::SubmitSucceeded { .. } => refresh(state, sign_in.clone()),
            ProviderConnectEvent::SubmitFailed { error, .. } => unchanged(
                ProviderConnectState::Entering {
                    selection: selection_at(selection, selection.attempt),
                    sign_in: sign_in.clone(),
                    error: Some(EntryError::Rejected { message: error }),
                },
                Vec::new(),
            ),
            _ => unchanged(state.clone(), Vec::new()),
        };
    }

    if matches!(state, ProviderConnectState::Waiting { .. }) {
        return polled(state, event);
    }

    if let ProviderConnectState::Refreshing { selection, sign_in } = state {
        return match event {
            ProviderConnectEvent::RefreshSucceeded { .. } => ProviderConnectTransition {
                state: ProviderConnectState::Connected {
                    selection: selection_at(selection, selection.attempt),
                    sign_in: sign_in.clone(),
                },
                effects: vec![ProviderConnectEffect::Complete {
                    method: sign_in.method().clone(),
                }],
            },
            ProviderConnectEvent::RefreshFailed { error, .. } => unchanged(
                ProviderConnectState::Failed {
                    selection: selection_at(selection, selection.attempt),
                    error,
                    retry: ProviderRetry::Refresh {
                        sign_in: sign_in.clone(),
                    },
                },
                Vec::new(),
            ),
            _ => unchanged(state.clone(), Vec::new()),
        };
    }

    if matches!(state, ProviderConnectState::Connected { .. }) {
        return match (&event, state.sign_in()) {
            (ProviderConnectEvent::Refresh, Some(sign_in)) => refresh(state, sign_in.clone()),
            _ => unchanged(state.clone(), Vec::new()),
        };
    }

    if let ProviderConnectState::Failed {
        selection, retry, ..
    } = state
    {
        if !matches!(event, ProviderConnectEvent::Retry) {
            return unchanged(state.clone(), Vec::new());
        }

        return match retry {
            ProviderRetry::Refresh { sign_in } => refresh(state, sign_in.clone()),
            ProviderRetry::Poll { sign_in } => poll(state, sign_in.clone()),
            ProviderRetry::Start => select(
                selection.catalog.clone(),
                selection.method_index,
                selection.attempt + 1,
                Some(selection.answer.clone().unwrap_or_default()),
            ),
        };
    }

    unchanged(state.clone(), Vec::new())
}
