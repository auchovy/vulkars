// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 会话标题后台生成（对应 TS `SessionTitle`）。
//!
//! 首次提交用户消息后，为未命名会话在后台请求小模型生成标题；完成后
//! 更新会话信息并广播 [`Event::SessionCreated`]，让客户端按同 id 刷新标题。
//! 标题只是装饰：任何失败都静默吞掉，不影响回合本身。

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use protocol::config::ConfigInfo;
use protocol::event::Event;
use protocol::id::{MessageId, SessionId};
use protocol::message::{ContentPart, Message, Role};
use protocol::model::ModelInfo;

use crate::agent::{self, PROMPT_TITLE};
use crate::bus::EventBus;
use crate::credential::CredentialService;
use crate::model::{ModelCatalog, ModelResolver, ResolvedModel};
use crate::provider::{ProviderCatalog, ProviderRegistry};
use crate::session::Session;
use crate::store::SessionStore;

const MAX_LENGTH: usize = 100;
const MAX_CONTEXT_LENGTH: usize = 8_000;
const MAX_FIRST_MESSAGE_LENGTH: usize = 2_000;
// 标题只是装饰，单次请求不允许拖住会话。
const ATTEMPT_TIMEOUT: Duration = Duration::from_secs(8);
// 首轮会与目录刷新和会话自身的模型请求竞争，短暂失败要有界重试。
const GENERATE_ATTEMPTS: usize = 3;
const GENERATE_RETRY_DELAY: [Duration; 2] = [
    Duration::from_secs(2),
    Duration::from_secs(5),
];
const MINIMAL_REASONING_VARIANTS: [&str; 3] = ["none", "minimal", "low"];

/// 后台生成标题所需的依赖快照；由 `Runtime` 在回合开始时收集。
#[derive(Clone)]
pub(crate) struct TitleDeps {
    pub(crate) info: ConfigInfo,
    pub(crate) store: Arc<dyn SessionStore>,
    pub(crate) bus: EventBus,
    pub(crate) providers: ProviderCatalog,
    pub(crate) models: ModelCatalog,
    pub(crate) credentials: CredentialService,
    pub(crate) registry: ProviderRegistry,
    pub(crate) home: Option<PathBuf>,
}

struct ModelChoice {
    primary: ResolvedModel,
    selected: ResolvedModel,
}

/// 启动后台标题生成；会话已命名或没有用户消息时直接返回。
pub(crate) fn spawn(deps: TitleDeps, session_id: SessionId) {
    tokio::spawn(async move {
        generate(deps, session_id).await;
    });
}

async fn generate(deps: TitleDeps, session_id: SessionId) {
    let Ok(Some(session)) = deps.store.load(&session_id) else {
        return;
    };
    if !session.is_untitled() {
        return;
    }
    let Some((first_id, first_text)) = first_user(&session) else {
        return;
    };
    let text = prompt_text(&session, &first_id, &first_text);
    let Some(next) = generate_title(&deps, &session, &text).await else {
        return;
    };
    let Ok(Some(mut current)) = deps.store.load(&session_id) else {
        return;
    };
    if current.info.title != session.info.title
        || current.info.title.as_deref() == Some(next.as_str())
    {
        return;
    }
    current.info.title = Some(next);
    current.info.updated_at = crate::clock::now_millis();
    if deps.store.save_meta(&current).is_err() {
        return;
    }
    deps.bus.publish(Event::SessionCreated {
        session: current.info,
    });
}

fn first_user(session: &Session) -> Option<(MessageId, String)> {
    session
        .messages
        .iter()
        .find(|message| message.role == Role::User)
        .map(|message| (message.id.clone(), message_text(message)))
}

fn message_text(message: &Message) -> String {
    message
        .parts
        .iter()
        .filter_map(|part| match part {
            ContentPart::Text { text } => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

fn prompt_text(
    session: &Session,
    first_id: &MessageId,
    first_text: &str,
) -> String {
    if session.is_untitled() {
        return message_prompt(first_text);
    }
    let original = format!(
        "Original request:\n{}",
        first_text
            .chars()
            .take(MAX_FIRST_MESSAGE_LENGTH)
            .collect::<String>()
    );
    let recent = recent_conversation(session, first_id);
    if recent.is_empty() {
        return conversation_prompt(&original);
    }
    let prefix = format!("{original}\n\nRecent conversation:\n");
    let budget = MAX_CONTEXT_LENGTH
        .saturating_sub(conversation_prompt("").chars().count())
        .saturating_sub(prefix.chars().count());
    let skip = recent.chars().count().saturating_sub(budget);
    let tail: String = recent.chars().skip(skip).collect();
    conversation_prompt(&format!("{prefix}{tail}"))
}

fn recent_conversation(session: &Session, first_id: &MessageId) -> String {
    session.messages[session.context_start()..]
        .iter()
        .flat_map(|message| match message.role {
            Role::User if &message.id != first_id => {
                vec![format!("User: {}", message_text(message).trim())]
            }
            Role::Assistant => {
                let text = message
                    .parts
                    .iter()
                    .filter_map(|part| match part {
                        ContentPart::Text { text } => Some(text.trim()),
                        _ => None,
                    })
                    .filter(|text| !text.is_empty())
                    .collect::<Vec<_>>()
                    .join("\n");
                if text.is_empty() {
                    vec![]
                } else {
                    vec![format!("Assistant: {text}")]
                }
            }
            _ => vec![],
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

fn message_prompt(text: &str) -> String {
    format!(
        "Here is the first message of the conversation:\n\n<message>\n{text}\n</message>\n\nReply with only the title."
    )
}

fn conversation_prompt(text: &str) -> String {
    format!(
        "Here is the conversation so far:\n\n<conversation>\n{text}\n</conversation>\n\nReply with only the title."
    )
}

async fn generate_title(
    deps: &TitleDeps,
    session: &Session,
    text: &str,
) -> Option<String> {
    for round in 0..GENERATE_ATTEMPTS {
        if let Some(choice) = select_title(deps, session) {
            let model = if round == 0 {
                &choice.selected
            } else {
                &choice.primary
            };
            if let Some(title) = attempt(deps, model, text).await {
                return Some(title);
            }
        }
        if let Some(delay) = GENERATE_RETRY_DELAY.get(round) {
            tokio::time::sleep(*delay).await;
        }
    }
    None
}

fn select_title(deps: &TitleDeps, session: &Session) -> Option<ModelChoice> {
    let title_agent =
        agent::get(&deps.info, deps.home.as_deref(), "title")?;
    let agent_model = title_agent.model;
    let resolver = ModelResolver::new(
        &deps.models,
        &deps.providers,
        &deps.credentials,
    );
    let primary = match resolver.resolve(session.model.clone()) {
        Ok(Some(model)) => model,
        Ok(None) => resolver.resolve(None).ok().flatten()?,
        Err(_) => return None,
    };
    let candidate = agent_model
        .and_then(|selection| {
            let info = deps
                .models
                .get(&selection.provider_id, &selection.model)?;
            let variant = selection
                .variant
                .or_else(|| minimal_variant(info).map(str::to_owned));
            Some((info.clone(), variant))
        })
        .or_else(|| {
            deps.models
                .small(&primary.selected.provider_id)
                .map(|small| {
                    let variant = minimal_variant(small).map(str::to_owned);
                    (small.clone(), variant)
                })
        })
        .or_else(|| {
            lower_variant(&primary.selected, primary.variant.as_deref())
                .map(|variant| {
                    (primary.selected.clone(), Some(variant.to_owned()))
                })
        });
    let selected = candidate
        .and_then(|(info, variant)| {
            let variant = variant.as_deref().filter(|id| *id != "default");
            resolver.prepare(info, variant).ok()
        })
        .unwrap_or_else(|| primary.clone());
    Some(ModelChoice { primary, selected })
}

fn minimal_variant(info: &ModelInfo) -> Option<&str> {
    MINIMAL_REASONING_VARIANTS.iter().copied().find(|id| {
        info.variants.iter().any(|variant| variant.id == *id)
    })
}

/// `none`/`minimal` 总是减少推理；`low` 只在排名低于会话已选变体时使用。
fn lower_variant(
    info: &ModelInfo,
    selected: Option<&str>,
) -> Option<&'static str> {
    let rank = |id: &str| {
        info.variants
            .iter()
            .position(|variant| variant.id == id)
    };
    let selected_rank = selected.and_then(|id| rank(id));
    MINIMAL_REASONING_VARIANTS.iter().copied().find(|id| {
        let Some(id_rank) = rank(*id) else {
            return false;
        };
        *id != "low" || selected_rank.is_some_and(|rank| id_rank < rank)
    })
}

async fn attempt(
    deps: &TitleDeps,
    model: &ResolvedModel,
    text: &str,
) -> Option<String> {
    let provider = deps
        .registry
        .get(&model.selected.provider_id)
        .unwrap_or_else(|| crate::provider::adapter(model.vendor));
    let message = Message {
        id: crate::ids::message_id(),
        role: Role::User,
        parts: vec![ContentPart::Text {
            text: text.to_owned(),
        }],
        created_at: crate::clock::now_millis(),
    };
    let request = model.request(
        PROMPT_TITLE.to_owned(),
        vec![message],
        Vec::new(),
    );
    let reply = tokio::time::timeout(
        ATTEMPT_TIMEOUT,
        crate::model::stream_text(provider.as_ref(), request),
    )
    .await
    .ok()?
    .ok()?;
    parse_title(&reply)
}

fn parse_title(reply: &str) -> Option<String> {
    let line = reply
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())?;
    let line = strip_quotes(line).trim();
    if line.is_empty() {
        return None;
    }
    Some(truncate(line, MAX_LENGTH))
}

fn strip_quotes(value: &str) -> &str {
    for (open, close) in [
        ('"', '"'),
        ('\'', '\''),
        ('“', '”'),
        ('‘', '’'),
    ] {
        if let Some(inner) = value
            .strip_prefix(open)
            .and_then(|rest| rest.strip_suffix(close))
        {
            return inner.trim();
        }
    }
    value
}

fn truncate(value: &str, max: usize) -> String {
    if value.chars().count() <= max {
        return value.to_owned();
    }
    let keep = max.saturating_sub(3);
    format!("{}...", value.chars().take(keep).collect::<String>())
}
