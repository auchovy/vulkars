// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use super::model::{IntegrationInfo, IntegrationMethod};
use super::state::{
    EntryError, ProviderAuthorization, ProviderConnectState, ProviderConnectStatus,
    ProviderSignIn, SignInKind,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProviderConnectScreen {
    Busy,
    Methods,
    EnvironmentOnly,
    Form,
    Failed,
    Key,
    Code,
    Browser,
    Command,
}

impl ProviderConnectScreen {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Busy => "busy",
            Self::Methods => "methods",
            Self::EnvironmentOnly => "environment-only",
            Self::Form => "form",
            Self::Failed => "failed",
            Self::Key => "key",
            Self::Code => "code",
            Self::Browser => "browser",
            Self::Command => "command",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ProviderConnectView {
    pub status: ProviderConnectStatus,
    pub screen: ProviderConnectScreen,
    pub integration: Option<IntegrationInfo>,
    pub methods: Vec<IntegrationMethod>,
    pub method_index: Option<usize>,
    pub method: Option<IntegrationMethod>,
    pub authorization: Option<ProviderAuthorization>,
    pub browser_failed: bool,
    pub command_output: String,
    pub entry_error: Option<EntryError>,
    pub submitting: bool,
    pub error: Option<String>,
    pub authorizing: bool,
}

fn screen_of(state: &ProviderConnectState) -> ProviderConnectScreen {
    match state {
        ProviderConnectState::Choosing { catalog, .. } => {
            if catalog.methods.is_empty() {
                ProviderConnectScreen::EnvironmentOnly
            } else {
                ProviderConnectScreen::Methods
            }
        }
        ProviderConnectState::Form { .. } => ProviderConnectScreen::Form,
        ProviderConnectState::Failed { .. } => ProviderConnectScreen::Failed,
        _ => match state.sign_in() {
            Some(sign_in) => match sign_in.kind() {
                SignInKind::Key => ProviderConnectScreen::Key,
                SignInKind::Code => ProviderConnectScreen::Code,
                SignInKind::Browser => ProviderConnectScreen::Browser,
                SignInKind::Command => ProviderConnectScreen::Command,
                SignInKind::External => ProviderConnectScreen::Busy,
            },
            None => ProviderConnectScreen::Busy,
        },
    }
}

pub fn select_provider_connect_view(state: &ProviderConnectState) -> ProviderConnectView {
    let catalog = state.catalog();
    let sign_in = state.sign_in();
    let authorization = sign_in.and_then(ProviderSignIn::authorization).cloned();
    let method_index = state.selection().map(|selection| selection.method_index);
    let methods = catalog.map_or_else(Vec::new, |catalog| catalog.methods.clone());
    let method = method_index.and_then(|index| methods.get(index).cloned());
    let browser_failed = sign_in.is_some_and(ProviderSignIn::browser_failed);
    let command_output = match sign_in {
        Some(ProviderSignIn::Command { output, .. }) => output.clone(),
        _ => String::new(),
    };
    let entry_error = match state {
        ProviderConnectState::Entering { error, .. } => error.clone(),
        _ => None,
    };
    let status = state.status();

    ProviderConnectView {
        status,
        screen: screen_of(state),
        integration: catalog.and_then(|catalog| catalog.integration.clone()),
        methods,
        method_index,
        method,
        authorization: authorization.clone(),
        browser_failed,
        command_output,
        entry_error,
        submitting: matches!(
            status,
            ProviderConnectStatus::Submitting | ProviderConnectStatus::Refreshing
        ),
        error: match state {
            ProviderConnectState::Failed { error, .. } => Some(error.clone()),
            _ => None,
        },
        authorizing: authorization.is_some()
            && matches!(
                status,
                ProviderConnectStatus::Waiting
                    | ProviderConnectStatus::Entering
                    | ProviderConnectStatus::Submitting
                    | ProviderConnectStatus::Refreshing
            ),
    }
}
