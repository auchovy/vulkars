// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use crate::servers::registry::server_address;

use super::link::{bare_server_address, legacy_pairing_link, pairing_link};
use super::{ServerHttp, ServerHttpBase};
use super::state::{
    ConnectMethod, SERVER_CONNECT_TIMEOUT_MS, ServerConnectDraft, ServerConnectEffect,
    ServerConnectError, ServerConnectEvent, ServerConnectField, ServerConnectForm,
    ServerConnectState, ServerConnectTarget, ServerConnectTransition, ServerOriginal,
    ServerSaveAction,
};

fn editing(form: &ServerConnectForm, draft: ServerConnectDraft) -> ServerConnectState {
    ServerConnectState::Editing {
        form: ServerConnectForm {
            attempt: form.attempt,
            target: form.target.clone(),
            draft,
        },
        error: None,
    }
}

fn editing_with_error(
    form: &ServerConnectForm,
    draft: ServerConnectDraft,
    error: ServerConnectError,
) -> ServerConnectState {
    ServerConnectState::Editing {
        form: ServerConnectForm {
            attempt: form.attempt,
            target: form.target.clone(),
            draft,
        },
        error: Some(error),
    }
}

fn map_target(state: ServerConnectState, target: ServerConnectTarget) -> ServerConnectState {
    let form = ServerConnectForm {
        attempt: state.attempt(),
        target,
        draft: state.draft().clone(),
    };

    match state {
        ServerConnectState::Editing { error, .. } => {
            ServerConnectState::Editing { form, error }
        }
        ServerConnectState::Scanning { .. } => ServerConnectState::Scanning { form },
        ServerConnectState::Submitting { fallback_url, .. } => {
            ServerConnectState::Submitting {
                form,
                fallback_url,
            }
        }
        ServerConnectState::Closed { .. } => ServerConnectState::Closed { form },
    }
}

pub fn transition_server_connect(
    state: &ServerConnectState,
    event: ServerConnectEvent,
) -> ServerConnectTransition {
    let same = || ServerConnectTransition {
        state: state.clone(),
        effects: Vec::new(),
    };

    if matches!(state, ServerConnectState::Closed { .. }) {
        return same();
    }

    if matches!(event, ServerConnectEvent::Disposed) {
        let effects = if matches!(state, ServerConnectState::Submitting { .. }) {
            vec![ServerConnectEffect::TimerStop]
        } else {
            Vec::new()
        };
        let form = state.form().clone();

        return ServerConnectTransition {
            state: ServerConnectState::Closed { form },
            effects,
        };
    }

    if let ServerConnectEvent::OriginalSynced { original } = event {
        return synced(state, original);
    }

    if let ServerConnectState::Scanning { form } = state {
        return match event {
            ServerConnectEvent::ScanCancelled => ServerConnectTransition {
                state: editing(form, form.draft.clone()),
                effects: Vec::new(),
            },
            ServerConnectEvent::ScanCompleted { link } => {
                let draft = ServerConnectDraft {
                    method: ConnectMethod::Link,
                    link,
                    ..form.draft.clone()
                };

                submit(form, draft)
            }
            _ => same(),
        };
    }

    if let ServerConnectState::Submitting {
        form,
        fallback_url,
    } = state
    {
        let attempt = match &event {
            ServerConnectEvent::SubmitSucceeded { attempt, .. }
            | ServerConnectEvent::SubmitFailed { attempt, .. }
            | ServerConnectEvent::SubmitTimedOut { attempt } => *attempt,
            _ => return same(),
        };

        if attempt != form.attempt {
            return same();
        }

        return match event {
            ServerConnectEvent::SubmitSucceeded { http, .. } => saved(form, http),
            ServerConnectEvent::SubmitFailed { error, .. } => ServerConnectTransition {
                state: editing_with_error(form, form.draft.clone(), error),
                effects: vec![ServerConnectEffect::TimerStop],
            },
            ServerConnectEvent::SubmitTimedOut { .. } => ServerConnectTransition {
                state: editing_with_error(
                    form,
                    form.draft.clone(),
                    ServerConnectError::ConnectionFailed {
                        url: fallback_url.clone(),
                    },
                ),
                effects: vec![ServerConnectEffect::TimerStop],
            },
            _ => same(),
        };
    }

    let error = state.error().cloned();

    match event {
        ServerConnectEvent::MethodChanged { method } => {
            let form = state.form();

            if form.draft.method == method && error.is_none() {
                return same();
            }

            let draft = ServerConnectDraft {
                method,
                ..form.draft.clone()
            };

            ServerConnectTransition {
                state: editing(form, draft),
                effects: Vec::new(),
            }
        }
        ServerConnectEvent::FieldChanged { field, value } => {
            let form = state.form();
            let current = match field {
                ServerConnectField::Link => &form.draft.link,
                ServerConnectField::Url => &form.draft.url,
                ServerConnectField::Name => &form.draft.name,
                ServerConnectField::Password => &form.draft.password,
            };

            if *current == value && error.is_none() {
                return same();
            }

            let mut draft = form.draft.clone();

            match field {
                ServerConnectField::Link => draft.link = value,
                ServerConnectField::Url => draft.url = value,
                ServerConnectField::Name => draft.name = value,
                ServerConnectField::Password => draft.password = value,
            }

            ServerConnectTransition {
                state: editing(form, draft),
                effects: Vec::new(),
            }
        }
        ServerConnectEvent::ScanStarted => {
            let form = state.form().clone();

            ServerConnectTransition {
                state: ServerConnectState::Scanning { form },
                effects: Vec::new(),
            }
        }
        ServerConnectEvent::Submitted => {
            let form = state.form().clone();

            submit(&form, form.draft.clone())
        }
        _ => same(),
    }
}

fn submit(form: &ServerConnectForm, draft: ServerConnectDraft) -> ServerConnectTransition {
    let value = match draft.method {
        ConnectMethod::Link => draft.link.clone(),
        ConnectMethod::Password => draft.url.clone(),
    };
    let attempt = form.attempt + 1;
    let timer = ServerConnectEffect::TimerStart {
        attempt,
        timeout_ms: SERVER_CONNECT_TIMEOUT_MS,
    };
    let original = match &form.target {
        ServerConnectTarget::Edit { original } => Some(original),
        _ => None,
    };

    if let Some(link) = pairing_link(&value) {
        let preferred_url = original
            .map(|original| original.url.clone())
            .or_else(|| match &form.target {
                ServerConnectTarget::Connect { url } => url.clone(),
                _ => None,
            });
        let fallback_url = preferred_url
            .clone()
            .or_else(|| link.urls.first().cloned())
            .unwrap_or_else(|| value.clone());
        let next_form = ServerConnectForm {
            attempt,
            target: form.target.clone(),
            draft: draft.clone(),
        };

        return ServerConnectTransition {
            state: ServerConnectState::Submitting {
                form: next_form,
                fallback_url: fallback_url.clone(),
            },
            effects: vec![
                ServerConnectEffect::ConnectLink {
                    attempt,
                    link: value,
                    preferred_url,
                    fallback_url,
                },
                timer,
            ],
        };
    }

    if legacy_pairing_link(&value) {
        return ServerConnectTransition {
            state: editing_with_error(form, draft, ServerConnectError::LinkLegacy),
            effects: Vec::new(),
        };
    }

    if draft.method == ConnectMethod::Link {
        let Some(address) = bare_server_address(&value) else {
            return ServerConnectTransition {
                state: editing_with_error(form, draft, ServerConnectError::LinkInvalid),
                effects: Vec::new(),
            };
        };

        let next_draft = ServerConnectDraft {
            method: ConnectMethod::Password,
            link: String::new(),
            url: address,
            ..draft
        };

        return ServerConnectTransition {
            state: editing(form, next_draft),
            effects: Vec::new(),
        };
    }

    let Some(url) = server_address(&value) else {
        return ServerConnectTransition {
            state: editing_with_error(form, draft, ServerConnectError::AddressInvalid),
            effects: Vec::new(),
        };
    };
    let password = (!draft.password.is_empty()).then(|| draft.password.clone());
    let trimmed_name = draft.name.trim();
    let display_name = (!trimmed_name.is_empty()).then(|| trimmed_name.to_string());

    if let Some(original) = original {
        if !original.unauthorized
            && url == original.url
            && display_name == original.display_name
            && password == original.password
        {
            return ServerConnectTransition {
                state: ServerConnectState::Closed {
                    form: form.clone(),
                },
                effects: vec![ServerConnectEffect::Close { saved: None }],
            };
        }
    }

    let http = ServerHttpBase { url: url.clone(), password };
    let next_form = ServerConnectForm {
        attempt,
        target: form.target.clone(),
        draft,
    };

    ServerConnectTransition {
        state: ServerConnectState::Submitting {
            form: next_form,
            fallback_url: url,
        },
        effects: vec![
            ServerConnectEffect::ConnectHttp { attempt, http },
            timer,
        ],
    }
}

fn saved(form: &ServerConnectForm, http: ServerHttpBase) -> ServerConnectTransition {
    if matches!(form.target, ServerConnectTarget::Connect { .. }) {
        return ServerConnectTransition {
            state: editing(form, form.draft.clone()),
            effects: vec![
                ServerConnectEffect::TimerStop,
                ServerConnectEffect::Save {
                    action: ServerSaveAction::Connect { http },
                },
            ],
        };
    }

    let trimmed_name = form.draft.name.trim();
    let connection = ServerHttp {
        display_name: (!trimmed_name.is_empty()).then(|| trimmed_name.to_string()),
        label: None,
        http,
    };
    let original = match &form.target {
        ServerConnectTarget::Edit { original } => Some(original),
        _ => None,
    };
    let action = match original {
        Some(original) if original.url != connection.http.url => {
            ServerSaveAction::Replace {
                original_url: original.url.clone(),
                connection: connection.clone(),
            }
        }
        _ => ServerSaveAction::Add {
            connection: connection.clone(),
        },
    };

    ServerConnectTransition {
        state: ServerConnectState::Closed {
            form: form.clone(),
        },
        effects: vec![
            ServerConnectEffect::TimerStop,
            ServerConnectEffect::Save { action },
            ServerConnectEffect::Close {
                saved: Some(connection),
            },
        ],
    }
}

fn synced(
    state: &ServerConnectState,
    original: Option<ServerOriginal>,
) -> ServerConnectTransition {
    let ServerConnectTarget::Edit { original: current } = state.target() else {
        return ServerConnectTransition {
            state: state.clone(),
            effects: Vec::new(),
        };
    };

    let Some(original) = original else {
        let form = state.form().clone();
        let mut effects = Vec::new();

        if matches!(state, ServerConnectState::Submitting { .. }) {
            effects.push(ServerConnectEffect::TimerStop);
        }

        effects.push(ServerConnectEffect::Close { saved: None });

        return ServerConnectTransition {
            state: ServerConnectState::Closed { form },
            effects,
        };
    };

    if current.url == original.url
        && current.display_name == original.display_name
        && current.password == original.password
        && current.unauthorized == original.unauthorized
    {
        return ServerConnectTransition {
            state: state.clone(),
            effects: Vec::new(),
        };
    }

    ServerConnectTransition {
        state: map_target(
            state.clone(),
            ServerConnectTarget::Edit { original },
        ),
        effects: Vec::new(),
    }
}
