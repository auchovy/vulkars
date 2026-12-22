// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 提供商设置页状态、数据投影与账号/自定义提供商通用规则。

use std::collections::{BTreeMap, BTreeSet, HashSet};

use gpui::{Context, FocusHandle, KeyDownEvent};
use serde_json::{Value, json};

use protocol::config::{ConfigEntry, ProviderPatch};
use protocol::credential::{CredentialCreateInput, CredentialValue};
use protocol::id::CredentialId;
use protocol::integration::{
    ConnectionMethod, ConnectionStatus, IntegrationConnection, IntegrationInfo,
};
use protocol::model::{ProviderActivation, ProviderInfo};
use protocol::provider::{ProviderModelsEntry, ProviderModelsInput};

use ui::widgets::TextInputKey;

use crate::providers::catalog;
use crate::settings::Screen;
use crate::settings::SettingsCommand;

/// 探测结果中的单个模型。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ModelOption {
    pub id: String,
    pub name: String,
}

/// 端点模型列表探测状态。
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Discovery {
    Idle,
    Loading,
    Ready(Vec<ModelOption>),
    Failed { message: String },
}

/// 自定义提供商编辑器模式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CustomMode {
    Create,
    Edit,
}

/// 自定义提供商表单草稿；API 密钥只留在草稿里，不写入配置。
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CustomDraft {
    pub id: String,
    pub name: String,
    pub base_url: String,
    pub api_key: String,
    pub models: Vec<String>,
}

impl CustomDraft {
    pub(crate) fn empty() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            base_url: String::new(),
            api_key: String::new(),
            models: Vec::new(),
        }
    }
}

/// 自定义提供商编辑器中正在运行的请求与表单状态。
pub(crate) struct CustomEditor {
    /// 当前保存请求的 attempt；0 表示尚未提交。
    pub attempt: u32,
    pub probe_attempt: u32,
    pub mode: CustomMode,
    pub draft: CustomDraft,
    pub original: CustomDraft,
    pub original_models: Vec<String>,
    pub discovery: Discovery,
    pub error: Option<String>,
    pub saving: bool,
    pub existing_key_loading: bool,
    pub focus_pending: bool,
    pub touched_base_url: bool,
    pub touched_id: bool,
    pub auto_id: bool,
    pub auto_name: bool,
    pub model_query: String,
    pub model_scope: ModelScope,
    pub manual_model: String,
    pub discard_confirm: bool,
    pub api_key_revealed: bool,
}

/// 模型选择列表中的一行：端点发现或手动添加。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ModelRow {
    pub id: String,
    pub name: String,
    pub manual: bool,
}

/// 编辑器输入字段，用于统一按键分发。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum EditorField {
    Name,
    Id,
    BaseUrl,
    ApiKey,
    ModelSearch,
    ManualModel,
}

/// 账号添加表单字段。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum AccountField {
    Label,
    Key,
}

/// 模型列表筛选范围。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ModelScope {
    All,
    Selected,
}

/// 删除自定义提供商确认框状态。
pub(crate) struct DeleteCustomDialog {
    pub attempt: u32,
    pub provider_id: String,
    pub name: String,
    pub models: usize,
    pub accounts: usize,
    pub deleting: bool,
    pub error: Option<String>,
}

/// 配置文档中可编辑的自定义提供商摘要。
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CustomProvider {
    pub id: String,
    pub name: String,
    pub base_url: Option<String>,
    pub models: Vec<String>,
}

/// 提供商连接的账号投影。
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ProviderAccount {
    pub id: CredentialId,
    pub label: String,
    pub status: Option<ConnectionStatus>,
}

/// 提供商凭据来源；决定行说明与是否允许保存密钥。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ProviderSource {
    Api,
    Account,
    Environment,
    Config,
    Custom,
    Other,
}

impl ProviderSource {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Api => "API 密钥",
            Self::Account => "已登录账户",
            Self::Environment => "环境变量",
            Self::Config => "配置文件",
            Self::Custom => "自定义提供商",
            Self::Other => "已连接",
        }
    }

    fn disconnectable_without_integration(self) -> bool {
        !matches!(self, Self::Environment | Self::Config)
    }
}

/// 等待确认的断开请求。
pub(crate) struct PendingDisconnect {
    pub provider_id: String,
    pub integration_id: String,
    pub provider_ids: Vec<String>,
    pub provider_name: String,
}

/// 已发出、等待结果的断开请求。
pub(crate) struct PendingDisconnectRun {
    pub attempt: u32,
    pub provider_ids: Vec<String>,
}

/// 正在内联重命名的账号。
pub(crate) struct RenameState {
    pub id: CredentialId,
    pub original: String,
    pub draft: String,
    /// 0 表示尚未发出保存请求。
    pub attempt: u32,
    pub need_focus: bool,
}

/// 正在内联新增的账号表单。
pub(crate) struct AccountForm {
    pub integration_id: String,
    pub label: String,
    pub key: String,
    pub saving: bool,
    pub attempt: Option<u32>,
    pub focus_pending: bool,
}

/// 等待结果的凭据删除请求。
pub(crate) struct PendingRemove {
    pub integration_id: String,
    pub attempt: u32,
    pub last: bool,
}

/// 乐观切换中的激活账号。
pub(crate) struct PendingActive {
    pub integration_id: String,
    pub id: CredentialId,
    pub attempt: u32,
}

/// 账号列表的交互状态（行下方与自定义表单共用）。
#[derive(Default)]
pub(crate) struct AccountState {
    pub revealed: HashSet<CredentialId>,
    pub menu: Option<CredentialId>,
    pub renaming: Option<RenameState>,
    pub confirming_remove: Option<CredentialId>,
    pub pending_remove: Option<PendingRemove>,
    pub adding: Option<AccountForm>,
    pub pending_active: Option<PendingActive>,
    pub error: Option<String>,
}

/// 编辑器与账号表单字段的焦点句柄。
pub(crate) struct ProviderFocus {
    pub base_url: FocusHandle,
    pub api_key: FocusHandle,
    pub name: FocusHandle,
    pub id: FocusHandle,
    pub model_search: FocusHandle,
    pub manual_model: FocusHandle,
    pub account_label: FocusHandle,
    pub account_key: FocusHandle,
    pub account_rename: FocusHandle,
}

impl ProviderFocus {
    fn new(cx: &mut Context<Screen>) -> Self {
        Self {
            base_url: cx.focus_handle(),
            api_key: cx.focus_handle(),
            name: cx.focus_handle(),
            id: cx.focus_handle(),
            model_search: cx.focus_handle(),
            manual_model: cx.focus_handle(),
            account_label: cx.focus_handle(),
            account_key: cx.focus_handle(),
            account_rename: cx.focus_handle(),
        }
    }
}

/// 提供商分页的交互状态；数据本身保存在 [`Screen`]。
pub(crate) struct ProvidersPage {
    pub loaded: bool,
    pub providers_error: Option<String>,
    pub config_loaded: bool,
    pub config_error: Option<String>,
    pub hidden: BTreeSet<String>,
    pub console_expanded: bool,
    pub row_menu: Option<String>,
    pub disconnect_confirm: Option<PendingDisconnect>,
    pub disconnecting: BTreeSet<String>,
    pub pending_disconnects: Vec<PendingDisconnectRun>,
    pub error: Option<String>,
    pub accounts: AccountState,
    pub editor: Option<CustomEditor>,
    pub delete_dialog: Option<DeleteCustomDialog>,
    pub picker_open: bool,
    pub focus: ProviderFocus,
    attempt: u32,
}

impl ProvidersPage {
    pub(crate) fn new(cx: &mut Context<Screen>) -> Self {
        Self {
            loaded: false,
            providers_error: None,
            config_loaded: false,
            config_error: None,
            hidden: BTreeSet::new(),
            console_expanded: false,
            row_menu: None,
            disconnect_confirm: None,
            disconnecting: BTreeSet::new(),
            pending_disconnects: Vec::new(),
            error: None,
            accounts: AccountState::default(),
            editor: None,
            delete_dialog: None,
            picker_open: false,
            focus: ProviderFocus::new(cx),
            attempt: 1,
        }
    }

    pub(crate) fn next_attempt(&mut self) -> u32 {
        let attempt = self.attempt;
        self.attempt = self.attempt.wrapping_add(1).max(1);
        attempt
    }

    /// 目录刷新后收起已经从目录中消失的隐藏项。
    pub(crate) fn on_catalog_synced(&mut self, providers: &[ProviderInfo]) {
        self.loaded = true;
        self.providers_error = None;
        self.hidden
            .retain(|id| providers.iter().any(|provider| provider.id.as_str() == id));
    }

    /// 集成刷新后，出现凭据连接的提供商视为重新连接，解除断开隐藏。
    pub(crate) fn on_integrations_synced(&mut self, integrations: &[IntegrationInfo]) {
        self.hidden.retain(|id| {
            !integrations
                .iter()
                .find(|integration| &integration.id == id)
                .is_some_and(|integration| {
                    integration.connections.iter().any(|connection| {
                        matches!(connection, IntegrationConnection::Credential { .. })
                    })
                })
        });
    }
}

/// 提供商对应的集成 ID。
pub(crate) fn integration_of(provider: &ProviderInfo) -> String {
    provider
        .integration_id
        .clone()
        .unwrap_or_else(|| provider.id.to_string())
}

pub(crate) fn integration_by_id<'a>(
    screen: &'a Screen,
    integration_id: &str,
) -> Option<&'a IntegrationInfo> {
    screen
        .integrations()
        .iter()
        .find(|integration| integration.id == integration_id)
}

pub(crate) fn accounts_of(integration: Option<&IntegrationInfo>) -> Vec<ProviderAccount> {
    integration
        .map(|integration| {
            integration
                .connections
                .iter()
                .filter_map(|connection| match connection {
                    IntegrationConnection::Credential {
                        id, label, status, ..
                    } => Some(ProviderAccount {
                        id: id.clone(),
                        label: label.clone(),
                        status: status.clone(),
                    }),
                    IntegrationConnection::Env { .. } => None,
                })
                .collect()
        })
        .unwrap_or_default()
}

fn is_active_credential(screen: &Screen, id: &CredentialId) -> bool {
    screen
        .credentials()
        .iter()
        .any(|entry| &entry.id == id && entry.active)
}

pub(crate) fn active_account_id(
    screen: &Screen,
    accounts: &[ProviderAccount],
) -> Option<CredentialId> {
    accounts
        .iter()
        .find(|account| is_active_credential(screen, &account.id))
        .map(|account| account.id.clone())
}

/// 正在乐观切换的激活账号。
pub(crate) fn pending_active_id(screen: &Screen, integration_id: &str) -> Option<CredentialId> {
    screen
        .providers_page()
        .accounts
        .pending_active
        .as_ref()
        .filter(|pending| pending.integration_id == integration_id)
        .map(|pending| pending.id.clone())
}

/// 列表展示用的激活账号：优先显示乐观切换值。
pub(crate) fn display_active_id(
    screen: &Screen,
    integration_id: &str,
    accounts: &[ProviderAccount],
) -> Option<CredentialId> {
    pending_active_id(screen, integration_id).or_else(|| active_account_id(screen, accounts))
}

pub(crate) fn account_busy(screen: &Screen) -> bool {
    let accounts = &screen.providers_page().accounts;
    accounts.pending_active.is_some()
        || accounts.pending_remove.is_some()
        || accounts.adding.as_ref().is_some_and(|form| form.saving)
        || accounts
            .renaming
            .as_ref()
            .is_some_and(|rename| rename.attempt != 0)
}

pub(crate) fn account_secret<'a>(screen: &'a Screen, id: &CredentialId) -> Option<&'a str> {
    screen
        .credentials()
        .iter()
        .find(|entry| &entry.id == id)
        .and_then(|entry| match &entry.value {
            CredentialValue::Key { key, .. } => Some(key.as_str()),
            _ => None,
        })
}

/// 编辑自定义提供商时，借用其当前激活的密钥做模型探测；不会写回表单。
pub(crate) fn existing_active_key(screen: &Screen, integration_id: &str) -> Option<String> {
    screen
        .credentials()
        .iter()
        .find(|entry| entry.integration_id == integration_id && entry.active)
        .and_then(|entry| match &entry.value {
            CredentialValue::Key { key, .. } => Some(key.clone()),
            _ => None,
        })
}

/// `sk-…abcd`：足以区分账号，又不把完整密钥放到界面上。
pub(crate) fn mask_secret(value: &str) -> String {
    let chars: Vec<char> = value.chars().collect();
    if chars.len() <= 8 {
        return "•".repeat(chars.len().max(4));
    }
    let head: String = chars[..3].iter().collect();
    let tail: String = chars[chars.len() - 4..].iter().collect();
    format!("{head}…{tail}")
}

pub(crate) fn custom_providers(screen: &Screen) -> Vec<CustomProvider> {
    let mut providers = Vec::new();
    for entry in screen.config_entries() {
        let ConfigEntry::Document { writable, info, .. } = entry else {
            continue;
        };
        if !writable.unwrap_or(false) {
            continue;
        }
        let Some(configured) = &info.providers else {
            continue;
        };
        for (id, provider) in configured {
            let base_url = provider
                .settings
                .as_ref()
                .and_then(|settings| settings.get("baseURL"))
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned);
            let models = provider
                .models
                .as_ref()
                .map(|models| models.keys().cloned().collect())
                .unwrap_or_default();
            providers.push(CustomProvider {
                id: id.clone(),
                name: provider.name.clone().unwrap_or_else(|| id.clone()),
                base_url,
                models,
            });
        }
    }
    providers
}

pub(crate) fn read_only_provider_ids(screen: &Screen) -> BTreeSet<String> {
    let mut ids = BTreeSet::new();
    for entry in screen.config_entries() {
        let ConfigEntry::Document { writable, info, .. } = entry else {
            continue;
        };
        if writable.unwrap_or(false) {
            continue;
        }
        if let Some(providers) = &info.providers {
            ids.extend(providers.keys().cloned());
        }
    }
    ids
}

pub(crate) fn custom_ids(screen: &Screen) -> BTreeSet<String> {
    custom_providers(screen)
        .into_iter()
        .map(|provider| provider.id)
        .collect()
}

pub(crate) fn custom_provider_by_id(screen: &Screen, id: &str) -> Option<CustomProvider> {
    custom_providers(screen)
        .into_iter()
        .find(|provider| provider.id == id)
}

pub(crate) fn console_group(screen: &Screen) -> Option<catalog::ConsoleProviderGroup> {
    let providers: Vec<catalog::ProviderInfo> = screen
        .providers()
        .iter()
        .map(|provider| catalog::ProviderInfo {
            id: provider.id.to_string(),
            name: provider.name.clone(),
            integration_id: provider.integration_id.clone(),
        })
        .collect();
    catalog::console_provider_group(&providers)
}

fn console_connected(screen: &Screen) -> bool {
    screen
        .integrations()
        .iter()
        .find(|integration| integration.id == "opencode")
        .is_some_and(|integration| {
            integration.connections.iter().any(|connection| {
                matches!(
                    connection,
                    IntegrationConnection::Credential { .. } | IntegrationConnection::Env { .. }
                )
            })
        })
}

fn has_paid_opencode_model(screen: &Screen) -> bool {
    screen.models().iter().any(|model| {
        model.provider_id.as_str() == "opencode" && model.cost.iter().any(|cost| cost.input > 0.0)
    })
}

/// 可用目录：按原版规则过滤无连接且仅有免费目录的 `opencode`，并把 `opencode-go` 置前。
pub(crate) fn base_available(screen: &Screen) -> Vec<&ProviderInfo> {
    let managed_console = console_group(screen).is_some();
    let console_connected = console_connected(screen);
    let paid = has_paid_opencode_model(screen);
    let mut providers: Vec<&ProviderInfo> = screen
        .providers()
        .iter()
        .filter(|provider| {
            provider.id.as_str() != "opencode" || managed_console || console_connected || paid
        })
        .collect();
    providers.sort_by_key(|provider| ai::provider_rank(provider.id.as_str()));
    providers
}

pub(crate) fn connected_providers(screen: &Screen) -> Vec<&ProviderInfo> {
    let page = screen.providers_page();
    base_available(screen)
        .into_iter()
        .filter(|provider| !page.hidden.contains(provider.id.as_str()))
        .collect()
}

pub(crate) fn grouped_ids(screen: &Screen) -> BTreeSet<String> {
    console_group(screen)
        .map(|group| {
            group
                .providers
                .iter()
                .map(|provider| provider.id.clone())
                .collect()
        })
        .unwrap_or_default()
}

pub(crate) fn displayed_providers(screen: &Screen) -> Vec<&ProviderInfo> {
    let grouped = grouped_ids(screen);
    let custom = custom_ids(screen);
    let read_only = read_only_provider_ids(screen);
    connected_providers(screen)
        .into_iter()
        .filter(|provider| {
            let id = provider.id.as_str();
            if grouped.contains(id) || custom.contains(id) {
                return false;
            }
            read_only.contains(id)
                || provider.activation == ProviderActivation::Enabled
                || integration_by_id(screen, &integration_of(provider))
                    .is_some_and(|integration| !integration.connections.is_empty())
        })
        .collect()
}

pub(crate) fn custom_rows(screen: &Screen) -> Vec<&ProviderInfo> {
    let grouped = grouped_ids(screen);
    let custom = custom_ids(screen);
    connected_providers(screen)
        .into_iter()
        .filter(|provider| {
            let id = provider.id.as_str();
            !grouped.contains(id) && custom.contains(id)
        })
        .collect()
}

/// 添加提供商弹窗中的候选：未连接的内置提供商，按名称字母顺序排列。
pub(crate) fn picker_providers(screen: &Screen) -> Vec<&IntegrationInfo> {
    let custom = custom_ids(screen);
    let mut items: Vec<&IntegrationInfo> = screen
        .integrations()
        .iter()
        .filter(|integration| !custom.contains(&integration.id))
        .filter(|integration| integration.connections.is_empty())
        .collect();
    items.sort_by(|left, right| {
        left.name
            .to_lowercase()
            .cmp(&right.name.to_lowercase())
            .then_with(|| left.id.cmp(&right.id))
    });
    items
}

pub(crate) fn provider_source(screen: &Screen, provider: &ProviderInfo) -> ProviderSource {
    if custom_ids(screen).contains(provider.id.as_str()) {
        return ProviderSource::Custom;
    }
    let integration = integration_by_id(screen, &integration_of(provider));
    if let Some(integration) = integration {
        if let Some(method) = integration
            .connections
            .iter()
            .find_map(|connection| match connection {
                IntegrationConnection::Credential { method, .. } => Some(*method),
                IntegrationConnection::Env { .. } => None,
            })
        {
            return match method {
                ConnectionMethod::Key => ProviderSource::Api,
                _ => ProviderSource::Account,
            };
        }
        if integration
            .connections
            .iter()
            .any(|connection| matches!(connection, IntegrationConnection::Env { .. }))
        {
            return ProviderSource::Environment;
        }
        return ProviderSource::Config;
    }
    ProviderSource::Other
}

pub(crate) fn provider_attention(
    screen: &Screen,
    provider: &ProviderInfo,
) -> Option<ConnectionStatus> {
    let integration = integration_by_id(screen, &integration_of(provider))?;
    let accounts = accounts_of(Some(integration));
    let active = pending_active_id(screen, &integration.id)
        .or_else(|| active_account_id(screen, &accounts))?;
    accounts
        .into_iter()
        .find(|account| account.id == active)
        .and_then(|account| account.status)
}

pub(crate) fn can_disconnect(screen: &Screen, provider: &ProviderInfo) -> bool {
    if let Some(integration) = integration_by_id(screen, &integration_of(provider)) {
        return integration
            .connections
            .iter()
            .any(|connection| matches!(connection, IntegrationConnection::Credential { .. }));
    }
    provider_source(screen, provider).disconnectable_without_integration()
}

pub(crate) fn can_manage_accounts(screen: &Screen, provider: &ProviderInfo) -> bool {
    let integration = integration_by_id(screen, &integration_of(provider));
    !accounts_of(integration).is_empty()
}

pub(crate) fn can_store_key(screen: &Screen, provider: &ProviderInfo) -> bool {
    provider_source(screen, provider) != ProviderSource::Environment
}

/// 自定义提供商 ID 规则：小写字母、数字和连字符，且以字母或数字开头。
pub(crate) fn valid_provider_id(id: &str) -> bool {
    let mut chars = id.chars();
    match chars.next() {
        Some(first) if first.is_ascii_lowercase() || first.is_ascii_digit() => {}
        _ => return false,
    }
    chars.all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-')
}

/// 解析 http/https URL 的主机名；无法解析或协议不符返回 `None`。
fn url_host(value: &str) -> Option<String> {
    let (scheme, rest) = value.split_once("://")?;
    if scheme != "http" && scheme != "https" {
        return None;
    }
    let authority = rest.split(['/', '?', '#']).next()?;
    if authority.is_empty() {
        return None;
    }
    let host_port = authority.rsplit('@').next().unwrap_or(authority);
    let host = host_port.split(':').next().unwrap_or(host_port);
    if host.is_empty()
        || host
            .chars()
            .any(|ch| !(ch.is_ascii_alphanumeric() || ch == '.' || ch == '-' || ch == '_'))
    {
        return None;
    }
    Some(host.to_owned())
}

pub(crate) fn base_url_valid(value: &str) -> bool {
    let value = value.trim();
    !value.is_empty() && url_host(value).is_some()
}

/// 从基础 URL 推断提供商 ID：去掉 `api.`/`www.`，取主机首段，非法字符折叠为 `-`。
pub(crate) fn suggest_provider_id(base_url: &str) -> String {
    let Some(host) = url_host(base_url.trim()) else {
        return String::new();
    };
    let lower = host.to_lowercase();
    let stripped = lower
        .strip_prefix("api.")
        .or_else(|| lower.strip_prefix("www."))
        .unwrap_or(&lower);
    let label = stripped.split('.').next().unwrap_or("");
    let mut id = String::new();
    let mut pending_dash = false;
    for ch in label.chars() {
        if ch.is_ascii_lowercase() || ch.is_ascii_digit() {
            if pending_dash && !id.is_empty() {
                id.push('-');
            }
            pending_dash = false;
            id.push(ch);
        } else {
            pending_dash = true;
        }
    }
    if valid_provider_id(&id) {
        id
    } else {
        String::new()
    }
}

/// 自动建议的 ID 已被占用时加 `-custom` 后缀，必要时继续编号。
pub(crate) fn available_provider_id(suggested: String, taken: &BTreeSet<String>) -> String {
    if !taken.contains(&suggested) {
        return suggested;
    }
    let stem = format!("{suggested}-custom");
    if !taken.contains(&stem) {
        return stem;
    }
    for index in 2..=taken.len() + 2 {
        let candidate = format!("{stem}-{index}");
        if !taken.contains(&candidate) {
            return candidate;
        }
    }
    stem
}

/// 由建议 ID 生成可读名称：`my-gateway` → `My Gateway`。
pub(crate) fn suggest_provider_name(id: &str) -> String {
    let mut name = String::new();
    let mut upper_next = true;
    for ch in id.chars() {
        if ch == '-' || ch == '_' {
            name.push(' ');
            upper_next = true;
            continue;
        }
        if upper_next && ch.is_ascii_lowercase() {
            name.push(ch.to_ascii_uppercase());
        } else {
            name.push(ch);
        }
        upper_next = false;
    }
    name.trim().to_owned()
}

/// 自定义提供商 ID 校验错误文案。
pub(crate) fn id_error(
    draft: &CustomDraft,
    taken: &BTreeSet<String>,
    mode: CustomMode,
) -> Option<&'static str> {
    let id = draft.id.trim();
    if id.is_empty() {
        return Some("请输入提供商 ID。");
    }
    if !valid_provider_id(id) {
        return Some("请使用小写字母、数字和连字符，并以字母或数字开头。");
    }
    if mode == CustomMode::Create && taken.contains(id) {
        return Some("该提供商 ID 已被使用。");
    }
    None
}

pub(crate) fn base_url_error(draft: &CustomDraft) -> Option<&'static str> {
    if base_url_valid(&draft.base_url) {
        None
    } else {
        Some("请输入完整的 http 或 https URL。")
    }
}

pub(crate) fn models_error(draft: &CustomDraft) -> Option<&'static str> {
    if draft.models.is_empty() {
        Some("请至少添加一个模型。")
    } else {
        None
    }
}

pub(crate) fn draft_valid(draft: &CustomDraft, taken: &BTreeSet<String>, mode: CustomMode) -> bool {
    id_error(draft, taken, mode).is_none()
        && base_url_error(draft).is_none()
        && models_error(draft).is_none()
}

/// 当前所有已占用的 provider ID：已连接目录、可编辑配置与只读配置。
pub(crate) fn taken_provider_ids(screen: &Screen) -> BTreeSet<String> {
    let mut ids: BTreeSet<String> = connected_providers(screen)
        .into_iter()
        .map(|provider| provider.id.to_string())
        .collect();
    ids.extend(custom_ids(screen));
    ids.extend(read_only_provider_ids(screen));
    ids
}

impl Screen {
    /// 打开“添加提供商”选择弹窗。
    pub(crate) fn open_provider_picker(&mut self) {
        self.providers_page_mut().picker_open = true;
    }

    /// 关闭“添加提供商”选择弹窗。
    pub(crate) fn close_provider_picker(&mut self) {
        self.providers_page_mut().picker_open = false;
    }

    /// 打开某提供商的连接对话框。
    pub(crate) fn open_provider_connect(&mut self, provider_id: &str, provider_name: &str) {
        self.providers_page_mut().picker_open = false;
        self.open_connect(provider_id, provider_name);
    }

    /// 打开行内“管理”菜单或关闭它。
    pub(crate) fn toggle_provider_menu(&mut self, provider_id: &str) {
        let page = self.providers_page_mut();
        if page.row_menu.as_deref() == Some(provider_id) {
            page.row_menu = None;
        } else {
            page.row_menu = Some(provider_id.to_owned());
        }
    }

    pub(crate) fn close_provider_menu(&mut self) {
        self.providers_page_mut().row_menu = None;
    }

    pub(crate) fn toggle_console_expanded(&mut self) {
        let page = self.providers_page_mut();
        page.console_expanded = !page.console_expanded;
    }

    /// 打开断开确认；Console 根会连带隐藏其工作区提供商。
    pub(crate) fn request_provider_disconnect(&mut self, provider: &ProviderInfo) {
        let group = console_group(self);
        let provider_ids = match &group {
            Some(group) if group.root.id == provider.id.as_str() => group
                .providers
                .iter()
                .map(|provider| provider.id.clone())
                .collect(),
            _ => vec![provider.id.to_string()],
        };
        let provider_name = match &group {
            Some(group) if group.root.id == provider.id.as_str() => "OpenCode Console".to_owned(),
            _ => provider.name.clone(),
        };
        let pending = PendingDisconnect {
            provider_id: provider.id.to_string(),
            integration_id: integration_of(provider),
            provider_ids,
            provider_name,
        };
        let page = self.providers_page_mut();
        page.row_menu = None;
        page.disconnect_confirm = Some(pending);
    }

    pub(crate) fn cancel_provider_disconnect(&mut self) {
        self.providers_page_mut().disconnect_confirm = None;
    }

    pub(crate) fn confirm_provider_disconnect(&mut self) {
        let pending = self.providers_page_mut().disconnect_confirm.take();
        let Some(pending) = pending else {
            return;
        };
        let page = self.providers_page_mut();
        if pending
            .provider_ids
            .iter()
            .any(|id| page.disconnecting.contains(id))
        {
            return;
        }
        for id in &pending.provider_ids {
            page.disconnecting.insert(id.clone());
        }
        let attempt = page.next_attempt();
        page.pending_disconnects.push(PendingDisconnectRun {
            attempt,
            provider_ids: pending.provider_ids,
        });
        self.push_settings_command(SettingsCommand::DisconnectProvider {
            attempt,
            integration_id: pending.integration_id,
        });
    }

    /// 处理断开结果；失败时恢复行并显示错误。
    pub(crate) fn finish_provider_disconnect(&mut self, attempt: u32, error: Option<String>) {
        let Some(run) = ({
            let page = self.providers_page_mut();
            let index = page
                .pending_disconnects
                .iter()
                .position(|run| run.attempt == attempt);
            index.map(|index| page.pending_disconnects.remove(index))
        }) else {
            return;
        };
        let catalog_ids: HashSet<String> = self
            .providers()
            .iter()
            .map(|provider| provider.id.to_string())
            .collect();
        let page = self.providers_page_mut();
        for id in &run.provider_ids {
            page.disconnecting.remove(id);
        }
        if let Some(error) = error {
            page.error = Some(error);
        } else {
            for id in &run.provider_ids {
                if catalog_ids.contains(id) {
                    page.hidden.insert(id.clone());
                }
            }
        }
    }

    pub(crate) fn retry_provider_catalog(&mut self) {
        let page = self.providers_page_mut();
        page.loaded = false;
        page.providers_error = None;
        self.push_settings_command(SettingsCommand::RefreshProviders);
    }

    pub(crate) fn retry_provider_config(&mut self) {
        let page = self.providers_page_mut();
        page.config_loaded = false;
        page.config_error = None;
        self.push_settings_command(SettingsCommand::LoadConfig);
    }

    pub(crate) fn dismiss_provider_error(&mut self) {
        self.providers_page_mut().error = None;
    }
}

/// 判断两份草稿是否相同，用于未保存关闭时触发丢弃确认。
pub(crate) fn same_draft(left: &CustomDraft, right: &CustomDraft) -> bool {
    left.id == right.id
        && left.name == right.name
        && left.base_url == right.base_url
        && left.api_key == right.api_key
        && left.models == right.models
}

pub(crate) fn editor_busy(editor: &CustomEditor) -> bool {
    editor.saving
}

pub(crate) fn editor_dirty(editor: &CustomEditor) -> bool {
    !same_draft(&editor.draft, &editor.original)
}

/// 编辑模式下保存的密钥仍在读取且用户未填新密钥。
pub(crate) fn editor_key_pending(_screen: &Screen, editor: &CustomEditor) -> bool {
    editor.mode == CustomMode::Edit
        && editor.existing_key_loading
        && editor.draft.api_key.is_empty()
}

/// 探测模型列表时是否有可用密钥。
pub(crate) fn editor_key_available(screen: &Screen, editor: &CustomEditor) -> bool {
    !editor.draft.api_key.trim().is_empty()
        || existing_active_key(screen, &editor.draft.id).is_some()
}

pub(crate) fn editor_can_submit(screen: &Screen, editor: &CustomEditor) -> bool {
    !editor.saving && draft_valid(&editor.draft, &taken_provider_ids(screen), editor.mode)
}

/// 模型选择面板的全部行：发现结果加手动添加但未在发现结果中的模型。
pub(crate) fn all_model_rows(editor: &CustomEditor) -> Vec<ModelRow> {
    let mut rows = Vec::new();
    if let Discovery::Ready(models) = &editor.discovery {
        for model in models {
            let name = if model.name.is_empty() {
                model.id.clone()
            } else {
                model.name.clone()
            };
            rows.push(ModelRow {
                id: model.id.clone(),
                name,
                manual: false,
            });
        }
    }
    let known: HashSet<String> = rows.iter().map(|row| row.id.clone()).collect();
    for id in &editor.draft.models {
        if !known.contains(id) {
            rows.push(ModelRow {
                id: id.clone(),
                name: id.clone(),
                manual: true,
            });
        }
    }
    rows
}

/// 按搜索框与“全部/已选”范围过滤后的可见行。
pub(crate) fn model_rows(editor: &CustomEditor) -> Vec<ModelRow> {
    let needle = editor.model_query.trim().to_lowercase();
    all_model_rows(editor)
        .into_iter()
        .filter(|row| {
            (editor.model_scope == ModelScope::All || editor.draft.models.contains(&row.id))
                && (needle.is_empty()
                    || row.id.to_lowercase().contains(&needle)
                    || row.name.to_lowercase().contains(&needle))
        })
        .collect()
}

fn request_failure(error: String) -> String {
    let message = error.trim();
    if message.is_empty() {
        "请求失败".to_owned()
    } else if message.starts_with("请求失败") {
        message.to_owned()
    } else {
        format!("请求失败：{message}")
    }
}

fn integration_of_credential(screen: &Screen, id: &CredentialId) -> Option<String> {
    if let Some(integration_id) = screen
        .credentials()
        .iter()
        .find(|entry| &entry.id == id)
        .map(|entry| entry.integration_id.clone())
    {
        return Some(integration_id);
    }
    screen
        .integrations()
        .iter()
        .find(|integration| {
            integration.connections.iter().any(|connection| {
                matches!(
                    connection,
                    IntegrationConnection::Credential { id: account_id, .. } if account_id == id
                )
            })
        })
        .map(|integration| integration.id.clone())
}

impl Screen {
    fn install_editor(
        &mut self,
        mode: CustomMode,
        draft: CustomDraft,
        original: CustomDraft,
        original_models: Vec<String>,
        existing_key_loading: bool,
    ) {
        let attempt = self.providers_page_mut().next_attempt();
        let page = self.providers_page_mut();
        page.row_menu = None;
        page.delete_dialog = None;
        page.disconnect_confirm = None;
        page.accounts.menu = None;
        page.accounts.renaming = None;
        page.accounts.confirming_remove = None;
        page.accounts.pending_remove = None;
        page.accounts.adding = None;
        page.accounts.pending_active = None;
        page.accounts.error = None;
        page.editor = Some(CustomEditor {
            attempt,
            probe_attempt: 0,
            mode,
            draft,
            original,
            original_models,
            discovery: Discovery::Idle,
            error: None,
            saving: false,
            existing_key_loading,
            focus_pending: true,
            touched_base_url: false,
            touched_id: false,
            auto_id: mode == CustomMode::Create,
            auto_name: mode == CustomMode::Create,
            model_query: String::new(),
            model_scope: ModelScope::All,
            manual_model: String::new(),
            discard_confirm: false,
            api_key_revealed: false,
        });
    }

    fn close_editor(&mut self) {
        let page = self.providers_page_mut();
        page.editor = None;
        page.accounts.menu = None;
        page.accounts.renaming = None;
        page.accounts.confirming_remove = None;
        page.accounts.pending_remove = None;
        page.accounts.adding = None;
        page.accounts.pending_active = None;
        page.accounts.error = None;
    }

    pub(crate) fn open_create_provider(&mut self) {
        self.providers_page_mut().picker_open = false;
        let draft = CustomDraft::empty();
        let original = draft.clone();
        self.install_editor(CustomMode::Create, draft, original, Vec::new(), false);
    }

    pub(crate) fn open_edit_provider(&mut self, provider_id: &str) {
        let Some(provider) = custom_provider_by_id(self, provider_id) else {
            return;
        };
        let draft = CustomDraft {
            id: provider.id.clone(),
            name: provider.name.clone(),
            base_url: provider.base_url.clone().unwrap_or_default(),
            api_key: String::new(),
            models: provider.models.clone(),
        };
        let original = draft.clone();
        let original_models = provider.models.clone();
        let existing_key_loading = !self.credentials_loaded();
        self.install_editor(
            CustomMode::Edit,
            draft,
            original,
            original_models,
            existing_key_loading,
        );
    }

    pub(crate) fn request_close_editor(&mut self) {
        let Some(editor) = self.providers_page().editor.as_ref() else {
            return;
        };
        if editor.saving {
            return;
        }
        if editor_dirty(editor) {
            if let Some(editor) = self.providers_page_mut().editor.as_mut() {
                editor.discard_confirm = true;
            }
        } else {
            self.close_editor();
        }
    }

    pub(crate) fn cancel_editor_discard(&mut self) {
        if let Some(editor) = self.providers_page_mut().editor.as_mut() {
            editor.discard_confirm = false;
        }
    }

    pub(crate) fn discard_editor_changes(&mut self) {
        self.close_editor();
    }

    /// 编辑器字段的按键处理；返回 true 表示事件已消费。
    pub(crate) fn editor_field_key(
        &mut self,
        field: EditorField,
        event: &KeyDownEvent,
        cx: &gpui::App,
    ) -> bool {
        let key = event.keystroke.key.to_lowercase();
        let is_saving = self
            .providers_page()
            .editor
            .as_ref()
            .is_none_or(|editor| editor.saving);
        if is_saving {
            return false;
        }
        if key == "escape" {
            if field == EditorField::ModelSearch {
                let cleared = self
                    .providers_page_mut()
                    .editor
                    .as_mut()
                    .is_some_and(|editor| {
                        if editor.model_query.is_empty() {
                            false
                        } else {
                            editor.model_query.clear();
                            true
                        }
                    });
                if !cleared {
                    self.request_close_editor();
                }
            } else {
                self.request_close_editor();
            }
            return true;
        }
        if key == "enter" {
            if field == EditorField::ManualModel {
                self.editor_add_manual_model();
            } else if field != EditorField::ModelSearch {
                self.submit_custom_editor();
            }
            return true;
        }

        self.editor_input_key(field, event, cx) != TextInputKey::Ignored
    }

    /// 在编辑器字段上执行一次文本编辑并联动自动 ID/名称；返回 true 表示文本已改变。
    pub(crate) fn edit_editor_field(
        &mut self,
        field: EditorField,
        edit: impl FnOnce(&mut String) -> bool,
    ) -> bool {
        let is_saving = self
            .providers_page()
            .editor
            .as_ref()
            .is_none_or(|editor| editor.saving);
        if is_saving {
            return false;
        }
        let taken = taken_provider_ids(self);
        let is_edit = self
            .providers_page()
            .editor
            .as_ref()
            .is_some_and(|editor| editor.mode == CustomMode::Edit);
        let Some(editor) = self.providers_page_mut().editor.as_mut() else {
            return false;
        };
        let changed = match field {
            EditorField::BaseUrl => {
                let before = editor.draft.base_url.trim().to_owned();
                let changed = edit(&mut editor.draft.base_url);
                if changed {
                    if editor.draft.base_url.trim() != before {
                        editor.discovery = Discovery::Idle;
                        editor.probe_attempt = 0;
                    }
                    if editor.mode == CustomMode::Create && editor.auto_id {
                        let id = available_provider_id(
                            suggest_provider_id(&editor.draft.base_url),
                            &taken,
                        );
                        editor.draft.id = id.clone();
                        if editor.auto_name {
                            editor.draft.name = suggest_provider_name(&id);
                        }
                    }
                }
                changed
            }
            EditorField::Id => {
                if is_edit {
                    false
                } else {
                    editor.auto_id = false;
                    let changed = edit(&mut editor.draft.id);
                    if changed && editor.auto_name {
                        editor.draft.name = suggest_provider_name(&editor.draft.id);
                    }
                    changed
                }
            }
            EditorField::Name => {
                editor.auto_name = false;
                edit(&mut editor.draft.name)
            }
            EditorField::ApiKey => edit(&mut editor.draft.api_key),
            EditorField::ModelSearch => edit(&mut editor.model_query),
            EditorField::ManualModel => edit(&mut editor.manual_model),
        };
        if changed {
            editor.error = None;
        }
        changed
    }

    /// 用 IME 提交后的完整文本替换编辑器字段。
    pub(crate) fn replace_editor_field_text(
        &mut self,
        field: EditorField,
        updated: String,
    ) -> bool {
        self.edit_editor_field(field, |text| {
            *text = updated;
            true
        })
    }

    /// 提供商 ID 失焦后启用错误提示。
    pub(crate) fn on_editor_id_blur(&mut self, cx: &mut Context<Self>) {
        if let Some(editor) = self.providers_page_mut().editor.as_mut() {
            editor.touched_id = true;
        }
        cx.notify();
    }

    /// 基础 URL 失焦时尝试自动探测模型。
    pub(crate) fn on_editor_base_url_blur(&mut self, cx: &mut Context<Self>) {
        {
            let Some(editor) = self.providers_page_mut().editor.as_mut() else {
                return;
            };
            editor.touched_base_url = true;
        }
        let should_start = self.providers_page().editor.as_ref().is_some_and(|editor| {
            !editor.saving
                && !editor.discard_confirm
                && editor.discovery == Discovery::Idle
                && base_url_valid(&editor.draft.base_url)
                && !editor_key_pending(self, editor)
                && editor_key_available(self, editor)
        });
        if should_start {
            self.editor_start_discovery();
        }
        cx.notify();
    }

    pub(crate) fn editor_start_discovery(&mut self) {
        let Some(editor) = self.providers_page().editor.as_ref() else {
            return;
        };
        if editor.saving || matches!(editor.discovery, Discovery::Loading) {
            return;
        }
        let mode = editor.mode;
        let base_url = editor.draft.base_url.trim().to_owned();
        let draft_key = editor.draft.api_key.clone();
        let provider_id = editor.draft.id.clone();
        let api_key = if !draft_key.is_empty() {
            Some(draft_key)
        } else if mode == CustomMode::Edit {
            existing_active_key(self, &provider_id)
        } else {
            None
        };

        let attempt = self.providers_page_mut().next_attempt();
        if let Some(editor) = self.providers_page_mut().editor.as_mut() {
            editor.probe_attempt = attempt;
            editor.discovery = Discovery::Loading;
            editor.error = None;
        }
        self.push_settings_command(SettingsCommand::ProbeProviderModels {
            attempt,
            input: ProviderModelsInput { base_url, api_key },
        });
    }

    pub(crate) fn apply_provider_models(
        &mut self,
        attempt: u32,
        entries: Vec<ProviderModelsEntry>,
        cx: &mut Context<Self>,
    ) {
        let Some(editor) = self.providers_page_mut().editor.as_mut() else {
            return;
        };
        if editor.saving || editor.probe_attempt == 0 || editor.probe_attempt != attempt {
            return;
        }
        editor.discovery = Discovery::Ready(
            entries
                .into_iter()
                .map(|entry| {
                    let name = entry
                        .name
                        .filter(|name| !name.is_empty())
                        .unwrap_or_else(|| entry.id.clone());
                    ModelOption { id: entry.id, name }
                })
                .collect(),
        );
        cx.notify();
    }

    pub(crate) fn apply_provider_models_failed(
        &mut self,
        attempt: u32,
        message: String,
        cx: &mut Context<Self>,
    ) {
        let Some(editor) = self.providers_page_mut().editor.as_mut() else {
            return;
        };
        if editor.saving || editor.probe_attempt == 0 || editor.probe_attempt != attempt {
            return;
        }
        editor.discovery = Discovery::Failed { message };
        cx.notify();
    }

    pub(crate) fn editor_toggle_model(&mut self, model_id: &str, checked: bool) {
        let Some(editor) = self.providers_page_mut().editor.as_mut() else {
            return;
        };
        if editor.saving {
            return;
        }
        if checked {
            if !editor.draft.models.iter().any(|id| id == model_id) {
                editor.draft.models.push(model_id.to_owned());
            }
        } else {
            editor.draft.models.retain(|id| id != model_id);
        }
        editor.error = None;
    }

    pub(crate) fn editor_toggle_visible_models(&mut self, ids: &[String], checked: bool) {
        let Some(editor) = self.providers_page_mut().editor.as_mut() else {
            return;
        };
        if editor.saving {
            return;
        }
        for id in ids {
            if checked {
                if !editor.draft.models.iter().any(|item| item == id) {
                    editor.draft.models.push(id.clone());
                }
            } else {
                editor.draft.models.retain(|item| item != id);
            }
        }
        editor.error = None;
    }

    pub(crate) fn editor_set_model_scope(&mut self, scope: ModelScope) {
        if let Some(editor) = self.providers_page_mut().editor.as_mut() {
            editor.model_scope = scope;
        }
    }

    pub(crate) fn editor_add_manual_model(&mut self) {
        let Some(editor) = self.providers_page_mut().editor.as_mut() else {
            return;
        };
        if editor.saving {
            return;
        }
        let id = editor.manual_model.trim().to_owned();
        if id.is_empty() || editor.draft.models.contains(&id) {
            return;
        }
        editor.draft.models.push(id);
        editor.manual_model.clear();
        editor.error = None;
    }

    pub(crate) fn editor_toggle_api_key_revealed(&mut self) {
        if let Some(editor) = self.providers_page_mut().editor.as_mut() {
            editor.api_key_revealed = !editor.api_key_revealed;
        }
    }

    pub(crate) fn submit_custom_editor(&mut self) {
        let taken = taken_provider_ids(self);
        let ready = self.providers_page().editor.as_ref().is_some_and(|editor| {
            !editor.saving && draft_valid(&editor.draft, &taken, editor.mode)
        });
        if !ready {
            return;
        }
        let attempt = self.providers_page_mut().next_attempt();
        let Some(editor) = self.providers_page_mut().editor.as_mut() else {
            return;
        };
        editor.saving = true;
        editor.attempt = attempt;
        editor.error = None;

        let draft = &editor.draft;
        let id = draft.id.clone();
        let mut models: BTreeMap<String, Value> = BTreeMap::new();
        for model_id in &draft.models {
            let entry = if editor.original_models.contains(model_id) {
                json!({})
            } else {
                json!({ "name": model_id })
            };
            models.insert(model_id.clone(), entry);
        }
        let mut settings: BTreeMap<String, Value> = BTreeMap::new();
        settings.insert(
            "baseURL".to_owned(),
            Value::String(draft.base_url.trim().to_owned()),
        );
        let patch = ProviderPatch {
            name: Some(if draft.name.trim().is_empty() {
                id.clone()
            } else {
                draft.name.trim().to_owned()
            }),
            package: ai::default_provider_info(&id).package,
            settings: Some(settings),
            models: Some(models),
            ..ProviderPatch::default()
        };
        let api_key = draft.api_key.clone();
        self.push_settings_command(SettingsCommand::SaveCustomProvider {
            attempt,
            id,
            patch,
            api_key,
        });
    }

    pub(crate) fn open_delete_custom_dialog(&mut self, provider_id: &str) {
        let Some(provider) = custom_provider_by_id(self, provider_id) else {
            return;
        };
        let credential_count = self
            .credentials()
            .iter()
            .filter(|entry| entry.integration_id == provider.id)
            .count();
        let accounts = integration_by_id(self, &provider.id)
            .map(|integration| accounts_of(Some(integration)).len())
            .unwrap_or(0)
            .max(credential_count);
        let attempt = self.providers_page_mut().next_attempt();
        let page = self.providers_page_mut();
        page.row_menu = None;
        page.delete_dialog = Some(DeleteCustomDialog {
            attempt,
            provider_id: provider.id,
            name: provider.name,
            models: provider.models.len(),
            accounts,
            deleting: false,
            error: None,
        });
    }

    pub(crate) fn cancel_delete_dialog(&mut self) {
        let page = self.providers_page_mut();
        if page
            .delete_dialog
            .as_ref()
            .is_some_and(|dialog| !dialog.deleting)
        {
            page.delete_dialog = None;
        }
    }

    pub(crate) fn confirm_delete_dialog(&mut self) {
        let ready = self
            .providers_page()
            .delete_dialog
            .as_ref()
            .is_some_and(|dialog| !dialog.deleting);
        if !ready {
            return;
        }
        let attempt = self.providers_page_mut().next_attempt();
        let Some(dialog) = self.providers_page_mut().delete_dialog.as_mut() else {
            return;
        };
        dialog.deleting = true;
        dialog.error = None;
        dialog.attempt = attempt;
        let id = dialog.provider_id.clone();
        self.push_settings_command(SettingsCommand::DeleteCustomProvider { attempt, id });
    }

    pub(crate) fn toggle_account_revealed(&mut self, id: &CredentialId) {
        let revealed = &mut self.providers_page_mut().accounts.revealed;
        if !revealed.remove(id) {
            revealed.insert(id.clone());
        }
    }

    pub(crate) fn toggle_account_menu(&mut self, id: &CredentialId) {
        let accounts = &mut self.providers_page_mut().accounts;
        if accounts.menu.as_ref() == Some(id) {
            accounts.menu = None;
        } else {
            accounts.menu = Some(id.clone());
        }
    }

    pub(crate) fn close_account_menu(&mut self) {
        self.providers_page_mut().accounts.menu = None;
    }

    pub(crate) fn request_account_rename(&mut self, id: &CredentialId, label: &str) {
        let accounts = &mut self.providers_page_mut().accounts;
        accounts.menu = None;
        accounts.confirming_remove = None;
        accounts.error = None;
        accounts.renaming = Some(RenameState {
            id: id.clone(),
            original: label.to_owned(),
            draft: label.to_owned(),
            attempt: 0,
            need_focus: true,
        });
    }

    pub(crate) fn account_rename_key(
        &mut self,
        event: &KeyDownEvent,
        cx: &mut Context<Self>,
    ) -> bool {
        let key = event.keystroke.key.to_lowercase();
        let editing = self
            .providers_page()
            .accounts
            .renaming
            .as_ref()
            .is_some_and(|rename| rename.attempt == 0);
        if !editing {
            return false;
        }
        if key == "escape" {
            self.providers_page_mut().accounts.renaming = None;
            return true;
        }
        if key == "enter" {
            self.submit_account_rename(cx);
            return true;
        }
        self.account_rename_input_key(event, cx) != TextInputKey::Ignored
    }

    pub(crate) fn submit_account_rename(&mut self, cx: &mut Context<Self>) {
        let Some(rename) = self.providers_page().accounts.renaming.as_ref() else {
            return;
        };
        if rename.attempt != 0 {
            return;
        }
        let id = rename.id.clone();
        let original = rename.original.clone();
        let label = rename.draft.trim().to_owned();
        if label.is_empty() || label == original {
            self.providers_page_mut().accounts.renaming = None;
            cx.notify();
            return;
        }
        let attempt = self.providers_page_mut().next_attempt();
        {
            let accounts = &mut self.providers_page_mut().accounts;
            accounts.error = None;
            if let Some(rename) = accounts.renaming.as_mut() {
                rename.attempt = attempt;
            }
        }
        self.push_settings_command(SettingsCommand::UpdateCredential { attempt, id, label });
        cx.notify();
    }

    pub(crate) fn open_account_form(&mut self, integration_id: &str) {
        let accounts = &mut self.providers_page_mut().accounts;
        accounts.menu = None;
        accounts.error = None;
        accounts.adding = Some(AccountForm {
            integration_id: integration_id.to_owned(),
            label: String::new(),
            key: String::new(),
            saving: false,
            attempt: None,
            focus_pending: true,
        });
    }

    pub(crate) fn cancel_account_form(&mut self) {
        let accounts = &mut self.providers_page_mut().accounts;
        accounts.adding = None;
        accounts.error = None;
    }

    pub(crate) fn account_field_key(
        &mut self,
        field: AccountField,
        event: &KeyDownEvent,
        cx: &gpui::App,
    ) -> bool {
        let saving = self
            .providers_page()
            .accounts
            .adding
            .as_ref()
            .is_none_or(|form| form.saving);
        if saving {
            return false;
        }
        let key = event.keystroke.key.to_lowercase();
        if key == "escape" {
            self.cancel_account_form();
            return true;
        }
        if key == "enter" {
            self.submit_account_form();
            return true;
        }
        self.account_input_key(field, event, cx) != TextInputKey::Ignored
    }

    /// 用 IME 提交后的完整文本替换账号表单字段。
    pub(crate) fn replace_account_field_text(
        &mut self,
        field: AccountField,
        updated: String,
    ) -> bool {
        let Some(form) = self.providers_page_mut().accounts.adding.as_mut() else {
            return false;
        };
        if form.saving {
            return false;
        }
        match field {
            AccountField::Label => form.label = updated,
            AccountField::Key => form.key = updated,
        }
        true
    }

    /// 用 IME 提交后的完整文本替换账号重命名草稿。
    pub(crate) fn replace_account_rename_text(&mut self, updated: String) -> bool {
        let Some(rename) = self.providers_page_mut().accounts.renaming.as_mut() else {
            return false;
        };
        if rename.attempt != 0 {
            return false;
        }
        rename.draft = updated;
        true
    }

    pub(crate) fn submit_account_form(&mut self) {
        let Some(form) = self.providers_page().accounts.adding.as_ref() else {
            return;
        };
        if form.saving {
            return;
        }
        let key = form.key.trim().to_owned();
        if key.is_empty() {
            return;
        }
        let integration_id = form.integration_id.clone();
        let label = form.label.trim().to_owned();
        let attempt = self.providers_page_mut().next_attempt();
        {
            let accounts = &mut self.providers_page_mut().accounts;
            accounts.error = None;
            if let Some(form) = accounts.adding.as_mut() {
                form.saving = true;
                form.attempt = Some(attempt);
            }
        }
        self.push_settings_command(SettingsCommand::CreateCredential {
            attempt,
            input: CredentialCreateInput {
                id: None,
                integration_id,
                label: if label.is_empty() { None } else { Some(label) },
                value: CredentialValue::Key {
                    key,
                    metadata: None,
                },
                activate: None,
            },
        });
    }

    pub(crate) fn activate_account(&mut self, integration_id: &str, account: &ProviderAccount) {
        if account_busy(self) || is_active_credential(self, &account.id) {
            return;
        }
        let attempt = self.providers_page_mut().next_attempt();
        {
            let accounts = &mut self.providers_page_mut().accounts;
            accounts.menu = None;
            accounts.error = None;
            accounts.pending_active = Some(PendingActive {
                integration_id: integration_id.to_owned(),
                id: account.id.clone(),
                attempt,
            });
        }
        self.push_settings_command(SettingsCommand::ActivateCredential {
            attempt,
            id: account.id.clone(),
        });
    }

    pub(crate) fn request_account_remove(&mut self, id: &CredentialId) {
        let accounts = &mut self.providers_page_mut().accounts;
        accounts.menu = None;
        accounts.renaming = None;
        accounts.error = None;
        accounts.confirming_remove = Some(id.clone());
    }

    pub(crate) fn cancel_account_remove(&mut self) {
        self.providers_page_mut().accounts.confirming_remove = None;
    }

    pub(crate) fn confirm_account_remove(&mut self, id: &CredentialId) {
        if account_busy(self) {
            return;
        }
        let Some(integration_id) = integration_of_credential(self, id) else {
            return;
        };
        let final_account = integration_by_id(self, &integration_id)
            .map(|integration| accounts_of(Some(integration)).len() == 1)
            .unwrap_or_else(|| {
                self.credentials()
                    .iter()
                    .filter(|entry| entry.integration_id == integration_id)
                    .count()
                    == 1
            });
        let attempt = self.providers_page_mut().next_attempt();
        {
            let accounts = &mut self.providers_page_mut().accounts;
            accounts.menu = None;
            accounts.confirming_remove = None;
            accounts.error = None;
            accounts.pending_remove = Some(PendingRemove {
                integration_id,
                attempt,
                last: final_account,
            });
        }
        self.push_settings_command(SettingsCommand::DeleteCredential {
            attempt,
            id: id.clone(),
        });
    }

    /// 统一处理设置页发出请求的成功/失败结果；返回是否由页面消费。
    pub(crate) fn handle_action_result(
        &mut self,
        attempt: u32,
        error: Option<String>,
        cx: &mut Context<Self>,
    ) -> bool {
        let failure = error.map(request_failure);

        let save_match = self
            .providers_page()
            .editor
            .as_ref()
            .is_some_and(|editor| editor.saving && editor.attempt == attempt);
        if save_match {
            match failure.clone() {
                None => self.close_editor(),
                Some(message) => {
                    if let Some(editor) = self.providers_page_mut().editor.as_mut() {
                        editor.saving = false;
                        editor.error = Some(message);
                    }
                }
            }
            cx.notify();
            return true;
        }

        let delete_match = self
            .providers_page()
            .delete_dialog
            .as_ref()
            .is_some_and(|dialog| dialog.deleting && dialog.attempt == attempt);
        if delete_match {
            match failure.clone() {
                None => {
                    self.providers_page_mut().delete_dialog = None;
                }
                Some(message) => {
                    if let Some(dialog) = self.providers_page_mut().delete_dialog.as_mut() {
                        dialog.deleting = false;
                        dialog.error = Some(message);
                    }
                }
            }
            cx.notify();
            return true;
        }

        let disconnect_match = self
            .providers_page()
            .pending_disconnects
            .iter()
            .any(|run| run.attempt == attempt);
        if disconnect_match {
            self.finish_provider_disconnect(attempt, failure.clone());
            cx.notify();
            return true;
        }

        let active_match = self
            .providers_page()
            .accounts
            .pending_active
            .as_ref()
            .is_some_and(|pending| pending.attempt == attempt);
        if active_match {
            let accounts = &mut self.providers_page_mut().accounts;
            accounts.pending_active = None;
            if let Some(message) = failure.clone() {
                accounts.error = Some(message);
            }
            cx.notify();
            return true;
        }

        let rename_match = self
            .providers_page()
            .accounts
            .renaming
            .as_ref()
            .is_some_and(|rename| rename.attempt == attempt && attempt != 0);
        if rename_match {
            match failure.clone() {
                None => {
                    self.providers_page_mut().accounts.renaming = None;
                }
                Some(message) => {
                    let accounts = &mut self.providers_page_mut().accounts;
                    accounts.error = Some(message);
                    if let Some(rename) = accounts.renaming.as_mut() {
                        rename.attempt = 0;
                        rename.need_focus = true;
                    }
                }
            }
            cx.notify();
            return true;
        }

        let remove_match = self
            .providers_page()
            .accounts
            .pending_remove
            .as_ref()
            .is_some_and(|pending| pending.attempt == attempt);
        if remove_match {
            let pending = self.providers_page_mut().accounts.pending_remove.take();
            if let Some(pending) = pending {
                match failure.clone() {
                    None => {
                        let close_editor =
                            pending.last
                                && self.providers_page().editor.as_ref().is_some_and(|editor| {
                                    editor.draft.id == pending.integration_id
                                });
                        if close_editor {
                            self.close_editor();
                        }
                    }
                    Some(message) => {
                        self.providers_page_mut().accounts.error = Some(message);
                    }
                }
            }
            cx.notify();
            return true;
        }

        let adding_match = self
            .providers_page()
            .accounts
            .adding
            .as_ref()
            .is_some_and(|form| form.attempt == Some(attempt));
        if adding_match {
            match failure.clone() {
                None => {
                    self.providers_page_mut().accounts.adding = None;
                }
                Some(message) => {
                    let accounts = &mut self.providers_page_mut().accounts;
                    accounts.error = Some(message);
                    if let Some(form) = accounts.adding.as_mut() {
                        form.saving = false;
                        form.attempt = None;
                    }
                }
            }
            cx.notify();
            return true;
        }

        false
    }
}
