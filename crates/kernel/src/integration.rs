// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 集成服务（对应 TS `Integration`）：集成目录、连接投影、表单校验、
//! 认证尝试生命周期与凭据写入。
//!
//! 目录只从配置的 provider 生成 key 与 env 方法；OAuth 与 command 尝试
//! 生命周期完整保留，其中 OAuth 尚无提供方实现注册，`connect` 会明确返回
//! 授权失败而不是悬空尝试。

use std::collections::{BTreeMap, HashMap, HashSet};
use std::process::Stdio;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use protocol::config::{ConfigInfo, PolicyAction, PolicyEffect, PolicyInfo};
use protocol::credential::{CredentialCreateInput, CredentialEntry, CredentialValue};
use protocol::event::Event;
use protocol::integration::{
    AttemptTime, CommandConnectInput, ConnectionMethod, ExternalConnectInput, FormAnswer,
    FormField, FormOption, FormStringFormat, FormValue, FormWhen, FormWhenOp, FormWhenValue,
    IntegrationAttempt, IntegrationAttemptStatus, IntegrationCommandAttempt,
    IntegrationCommandAttemptStatus, IntegrationConnection, IntegrationInfo, IntegrationMethod,
    KeyConnectInput, OAuthCompleteInput, OAuthConnectInput, OAuthMode,
};
use regex::Regex;
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncReadExt};
use tokio::sync::oneshot;

use crate::bus::EventBus;
use crate::clock::now_millis;
use crate::config::KernelConfig;
use crate::credential::CredentialService;
use crate::error::KernelError;
use crate::ids;

const ATTEMPT_LIFETIME_MS: u64 = 10 * 60 * 1000;
const TERMINAL_RETENTION_MS: u64 = 60 * 1000;

/// 集成目录与认证尝试的运行时状态。
#[derive(Clone)]
pub(crate) struct IntegrationService {
    credentials: CredentialService,
    bus: EventBus,
    catalog: Arc<Mutex<Vec<IntegrationInfo>>>,
    policies: Arc<Mutex<Vec<PolicyInfo>>>,
    oauth_attempts: Arc<Mutex<HashMap<String, OAuthAttemptRecord>>>,
    command_attempts: Arc<Mutex<HashMap<String, CommandAttemptRecord>>>,
}

/// 从启动配置与合并后的配置文档构建集成目录（对应 `ConfigProviderPlugin`）。
pub(crate) fn build_catalog(config: &KernelConfig, info: &ConfigInfo) -> Vec<IntegrationInfo> {
    let mut integrations: BTreeMap<String, IntegrationInfo> = BTreeMap::new();
    let mut apply = |id: String, name: Option<String>, env: Option<Vec<String>>| {
        let integration = integrations.entry(id.clone()).or_insert_with(|| {
            let mut integration = IntegrationInfo {
                id: id.clone(),
                name: id,
                metadata: None,
                methods: Vec::new(),
                connections: Vec::new(),
            };
            integration.methods.push(IntegrationMethod::Key {
                label: Some("Manually enter API Key".to_owned()),
                form: None,
            });
            integration
        });
        if let Some(name) = name.filter(|name| !name.is_empty()) {
            integration.name = name;
        }
        if let Some(names) = env {
            let method = IntegrationMethod::Env { names };
            match integration
                .methods
                .iter_mut()
                .find(|method| matches!(method, IntegrationMethod::Env { .. }))
            {
                Some(existing) => *existing = method,
                None => integration.methods.push(method),
            }
        }
    };
    for preset in ai::providers() {
        apply(
            preset.id.to_owned(),
            Some(preset.name.to_owned()),
            Some(
                preset
                    .env_names()
                    .iter()
                    .map(|name| (*name).to_owned())
                    .collect(),
            ),
        );
    }
    for legacy in &config.providers {
        apply(legacy.id.to_string(), None, None);
    }
    if let Some(providers) = &info.providers {
        for (id, provider) in providers {
            apply(id.clone(), provider.name.clone(), provider.env.clone());
        }
    }
    let mut list: Vec<IntegrationInfo> = integrations.into_values().collect();
    list.sort_by(|left, right| {
        let left_key = left.name.to_lowercase();
        let right_key = right.name.to_lowercase();
        left_key
            .cmp(&right_key)
            .then_with(|| left.name.cmp(&right.name))
    });
    list
}

impl IntegrationService {
    pub(crate) fn new(
        credentials: CredentialService,
        bus: EventBus,
        config: &KernelConfig,
        info: &ConfigInfo,
    ) -> Self {
        Self {
            credentials,
            bus,
            catalog: Arc::new(Mutex::new(build_catalog(config, info))),
            policies: Arc::new(Mutex::new(policies(info))),
            oauth_attempts: Arc::new(Mutex::new(HashMap::new())),
            command_attempts: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// 配置变化后重建目录与策略表；进行中的尝试继续保留。
    pub(crate) fn replace(&self, config: &KernelConfig, info: &ConfigInfo) {
        *lock(&self.catalog) = build_catalog(config, info);
        *lock(&self.policies) = policies(info);
    }

    pub(crate) fn list(&self) -> Result<Vec<IntegrationInfo>, KernelError> {
        let saved = self.credentials.list()?;
        let catalog = lock(&self.catalog);
        Ok(catalog
            .iter()
            .filter(|integration| is_mcp(integration) || !self.policy_denied(&integration.id))
            .map(|integration| project(integration, &saved))
            .collect())
    }

    pub(crate) fn get(&self, integration_id: &str) -> Result<IntegrationInfo, KernelError> {
        let integration = self.require_integration(integration_id)?;
        let saved = self.credentials.list()?;
        Ok(project(&integration, &saved))
    }

    pub(crate) fn connect_key(
        &self,
        integration_id: &str,
        input: KeyConnectInput,
    ) -> Result<(), KernelError> {
        self.require_connectable(integration_id)?;
        let integration = self.require_integration(integration_id)?;
        let Some(form) = integration.methods.iter().find_map(|method| match method {
            IntegrationMethod::Key { form, .. } => Some(form.clone()),
            _ => None,
        }) else {
            return Err(authorization(format!(
                "Key method not found: {integration_id}"
            )));
        };
        let answer = input.answer.unwrap_or_default();
        if let Some(error) = answer_error(form.as_deref(), &answer, Some("Key")) {
            return Err(authorization(error));
        }
        self.create_credential(
            &integration,
            input.label,
            CredentialValue::Key {
                key: input.key,
                metadata: answer_metadata(&answer),
            },
        )?;
        Ok(())
    }

    pub(crate) fn connect_external(
        &self,
        integration_id: &str,
        input: ExternalConnectInput,
    ) -> Result<(), KernelError> {
        self.require_connectable(integration_id)?;
        let integration = self.require_integration(integration_id)?;
        let Some((method_id, form)) = integration.methods.iter().find_map(|method| match method {
            IntegrationMethod::External { id, form, .. } if id == &input.method_id => {
                Some((id.clone(), form.clone()))
            }
            _ => None,
        }) else {
            return Err(authorization(format!(
                "External method not found: {}",
                input.method_id
            )));
        };
        let answer = input.answer.unwrap_or_default();
        if let Some(error) = answer_error(form.as_deref(), &answer, Some("External")) {
            return Err(authorization(error));
        }
        self.create_credential(
            &integration,
            input.label,
            CredentialValue::External {
                method_id,
                metadata: answer_metadata(&answer),
            },
        )?;
        Ok(())
    }

    pub(crate) fn connect_oauth(
        &self,
        integration_id: &str,
        input: OAuthConnectInput,
    ) -> Result<IntegrationAttempt, KernelError> {
        self.require_connectable(integration_id)?;
        let integration = self.require_integration(integration_id)?;
        let Some(form) = integration.methods.iter().find_map(|method| match method {
            IntegrationMethod::OAuth { id, form, .. } if id == &input.method_id => {
                Some(form.clone())
            }
            _ => None,
        }) else {
            return Err(authorization(format!(
                "OAuth method not found: {integration_id}/{}",
                input.method_id
            )));
        };
        let answer = input.answer.unwrap_or_default();
        if let Some(error) = answer_error(form.as_deref(), &answer, None) {
            return Err(authorization(error));
        }
        // 内核尚未注册 OAuth 提供方实现，无法生成授权地址；明确失败。
        Err(authorization("OAuth authorization is not available"))
    }

    pub(crate) fn oauth_status(
        &self,
        integration_id: &str,
        attempt_id: &str,
    ) -> Result<IntegrationAttemptStatus, KernelError> {
        self.require_integration(integration_id)?;
        self.scrub_oauth_attempts(now_ms());
        let attempts = lock(&self.oauth_attempts);
        let Some(record) = attempts
            .get(attempt_id)
            .filter(|record| record.integration_id == integration_id)
        else {
            return Err(attempt_not_found(attempt_id));
        };
        let time = record.time;
        Ok(match &record.state {
            OAuthAttemptState::Pending => IntegrationAttemptStatus::Pending { time },
            OAuthAttemptState::Complete => IntegrationAttemptStatus::Complete { time },
            OAuthAttemptState::Failed { message } => IntegrationAttemptStatus::Failed {
                message: default_message(message, "Authorization failed"),
                time,
            },
            OAuthAttemptState::Expired => IntegrationAttemptStatus::Expired { time },
        })
    }

    pub(crate) fn oauth_complete(
        &self,
        integration_id: &str,
        attempt_id: &str,
        input: OAuthCompleteInput,
    ) -> Result<(), KernelError> {
        self.require_integration(integration_id)?;
        self.scrub_oauth_attempts(now_ms());
        let mut attempts = lock(&self.oauth_attempts);
        let Some(record) = attempts
            .get_mut(attempt_id)
            .filter(|record| record.integration_id == integration_id)
        else {
            return Err(attempt_not_found(attempt_id));
        };
        if !matches!(&record.state, OAuthAttemptState::Pending) {
            return Ok(());
        }
        if record.mode == OAuthMode::Code && input.code.is_none() {
            return Err(KernelError::IntegrationCodeRequired);
        }
        if record.completing {
            return Err(authorization(format!(
                "OAuth attempt already completing: {attempt_id}"
            )));
        }
        record.completing = true;
        // 无提供方回调可执行，按授权失败结束本次尝试。
        record.state = OAuthAttemptState::Failed {
            message: "Authorization failed".to_owned(),
        };
        record.remove_at = Some(now_ms() + TERMINAL_RETENTION_MS);
        Err(authorization("Authorization failed"))
    }

    pub(crate) fn oauth_cancel(
        &self,
        integration_id: &str,
        attempt_id: &str,
    ) -> Result<(), KernelError> {
        self.scrub_oauth_attempts(now_ms());
        lock(&self.oauth_attempts).retain(|id, record| {
            id != attempt_id
                || record.integration_id != integration_id
                || !matches!(&record.state, OAuthAttemptState::Pending)
        });
        Ok(())
    }

    pub(crate) fn connect_command(
        &self,
        integration_id: &str,
        input: CommandConnectInput,
    ) -> Result<IntegrationCommandAttempt, KernelError> {
        self.require_connectable(integration_id)?;
        let integration = self.require_integration(integration_id)?;
        let Some(command) = integration.methods.iter().find_map(|method| match method {
            IntegrationMethod::Command { id, command, .. } if id == &input.method_id => {
                Some(command.clone())
            }
            _ => None,
        }) else {
            return Err(KernelError::IntegrationMethodNotFound {
                message: format!("Integration method not found: {}", input.method_id),
            });
        };
        let Some(program) = command
            .first()
            .filter(|program| !program.is_empty())
            .cloned()
        else {
            return Err(authorization(format!(
                "Command method not found: {integration_id}/{}",
                input.method_id
            )));
        };
        self.scrub_command_attempts(now_ms());
        let created = now_ms();
        let time = AttemptTime {
            created,
            expires: created + ATTEMPT_LIFETIME_MS,
        };
        let attempt_id = ids::integration_attempt_id();
        let (cancel_sender, cancel_receiver) = oneshot::channel();
        lock(&self.command_attempts).insert(
            attempt_id.clone(),
            CommandAttemptRecord {
                integration_id: integration_id.to_owned(),
                label: input.label,
                state: CommandAttemptState::Pending { message: None },
                time,
                remove_at: None,
                persisting: false,
                cancel: Some(cancel_sender),
            },
        );
        let args = command[1..].to_vec();
        let service = self.clone();
        let spawned_attempt_id = attempt_id.clone();
        tokio::spawn(async move {
            run_command_attempt(
                service,
                program,
                args,
                spawned_attempt_id,
                cancel_receiver,
                time,
            )
            .await;
        });
        Ok(IntegrationCommandAttempt { attempt_id, time })
    }

    pub(crate) fn command_status(
        &self,
        integration_id: &str,
        attempt_id: &str,
    ) -> Result<IntegrationCommandAttemptStatus, KernelError> {
        self.require_integration(integration_id)?;
        self.scrub_command_attempts(now_ms());
        let attempts = lock(&self.command_attempts);
        let Some(record) = attempts
            .get(attempt_id)
            .filter(|record| record.integration_id == integration_id)
        else {
            return Err(KernelError::IntegrationAttemptNotFound {
                message: format!("Command attempt not found: {attempt_id}"),
            });
        };
        let time = record.time;
        Ok(match &record.state {
            CommandAttemptState::Pending { message } => IntegrationCommandAttemptStatus::Pending {
                message: message.clone().filter(|message| !message.is_empty()),
                time,
            },
            CommandAttemptState::Complete => IntegrationCommandAttemptStatus::Complete { time },
            CommandAttemptState::Failed { message } => IntegrationCommandAttemptStatus::Failed {
                message: default_message(message, "Authentication failed"),
                time,
            },
            CommandAttemptState::Expired => IntegrationCommandAttemptStatus::Expired { time },
        })
    }

    pub(crate) fn command_cancel(
        &self,
        integration_id: &str,
        attempt_id: &str,
    ) -> Result<(), KernelError> {
        self.scrub_command_attempts(now_ms());
        let sender = {
            let mut attempts = lock(&self.command_attempts);
            let removable = attempts.get(attempt_id).is_some_and(|record| {
                record.integration_id == integration_id
                    && matches!(&record.state, CommandAttemptState::Pending { .. })
                    && !record.persisting
            });
            if !removable {
                return Ok(());
            }
            attempts.remove(attempt_id).and_then(|record| record.cancel)
        };
        if let Some(sender) = sender {
            let _ = sender.send(());
        }
        Ok(())
    }

    pub(crate) fn add_wellknown(&self, url: &str) -> Result<(), KernelError> {
        let origin = url.trim_end_matches('/');
        if self.policy_denied(origin) {
            return Err(KernelError::IntegrationPolicy {
                message: format!(
                    "Blocked by configuration policy: connecting {origin} is not allowed"
                ),
            });
        }
        // 简化：未实现 `.well-known/vulkara` 清单发现与持久化。
        Err(KernelError::IntegrationWellKnown {
            message: "Well-known discovery is not supported".to_owned(),
        })
    }

    fn require_integration(&self, integration_id: &str) -> Result<IntegrationInfo, KernelError> {
        lock(&self.catalog)
            .iter()
            .find(|integration| integration.id == integration_id)
            .cloned()
            .ok_or_else(|| KernelError::IntegrationNotFound {
                message: format!("Integration not found: {integration_id}"),
            })
    }

    fn require_connectable(&self, integration_id: &str) -> Result<(), KernelError> {
        let mcp = lock(&self.catalog)
            .iter()
            .find(|integration| integration.id == integration_id)
            .is_some_and(is_mcp);
        if mcp {
            return Ok(());
        }
        if self.policy_denied(integration_id) {
            return Err(KernelError::IntegrationPolicy {
                message: format!(
                    "Blocked by configuration policy: connecting {integration_id} is not allowed"
                ),
            });
        }
        Ok(())
    }

    /// 策略匹配支持 `*` 通配符。
    fn policy_denied(&self, integration_id: &str) -> bool {
        let policies = lock(&self.policies);
        policies
            .iter()
            .rev()
            .find(|policy| {
                policy.action == PolicyAction::IntegrationConnect
                    && wildcard_match(integration_id, &policy.resource)
            })
            .is_some_and(|policy| policy.effect == PolicyEffect::Deny)
    }

    fn create_credential(
        &self,
        integration: &IntegrationInfo,
        label: Option<String>,
        value: CredentialValue,
    ) -> Result<CredentialEntry, KernelError> {
        let label = match label {
            Some(label) => label,
            None => self.default_label(integration)?,
        };
        let entry = self.credentials.create(CredentialCreateInput {
            id: None,
            integration_id: integration.id.clone(),
            label: Some(label),
            value,
            activate: None,
        })?;
        self.bus.publish(Event::IntegrationUpdated {});
        Ok(entry)
    }

    fn default_label(&self, integration: &IntegrationInfo) -> Result<String, KernelError> {
        let saved = self.credentials.list()?;
        let labels: HashSet<&str> = saved
            .iter()
            .filter(|entry| entry.integration_id == integration.id)
            .map(|entry| entry.label.as_str())
            .collect();
        let name = integration.name.as_str();
        let candidate = (0..=labels.len())
            .map(|index| {
                if index == 0 {
                    name.to_owned()
                } else {
                    format!("{name} {}", index + 1)
                }
            })
            .find(|candidate| !labels.contains(candidate.as_str()));
        Ok(candidate.unwrap_or_else(|| name.to_owned()))
    }

    fn scrub_oauth_attempts(&self, now: u64) {
        let mut attempts = lock(&self.oauth_attempts);
        let mut remove = Vec::new();
        for (id, record) in attempts.iter_mut() {
            match &record.state {
                OAuthAttemptState::Pending => {
                    if !record.persisting && record.time.expires <= now {
                        record.state = OAuthAttemptState::Expired;
                        record.remove_at = Some(now + TERMINAL_RETENTION_MS);
                    }
                }
                _ => {
                    if record.remove_at.is_some_and(|remove_at| remove_at <= now) {
                        remove.push(id.clone());
                    }
                }
            }
        }
        for id in remove {
            attempts.remove(&id);
        }
    }

    fn scrub_command_attempts(&self, now: u64) {
        let mut expired: Vec<oneshot::Sender<()>> = Vec::new();
        {
            let mut attempts = lock(&self.command_attempts);
            let mut remove = Vec::new();
            for (id, record) in attempts.iter_mut() {
                match record.state {
                    CommandAttemptState::Pending { .. } => {
                        if !record.persisting && record.time.expires <= now {
                            record.state = CommandAttemptState::Expired;
                            record.remove_at = Some(now + TERMINAL_RETENTION_MS);
                            if let Some(sender) = record.cancel.take() {
                                expired.push(sender);
                            }
                        }
                    }
                    _ => {
                        if record.remove_at.is_some_and(|remove_at| remove_at <= now) {
                            remove.push(id.clone());
                        }
                    }
                }
            }
            for id in remove {
                attempts.remove(&id);
            }
        }
        for sender in expired {
            let _ = sender.send(());
        }
    }

    fn fail_command_attempt(&self, attempt_id: &str, message: String) {
        let mut attempts = lock(&self.command_attempts);
        let Some(record) = attempts.get_mut(attempt_id) else {
            return;
        };
        if !matches!(&record.state, CommandAttemptState::Pending { .. }) || record.persisting {
            return;
        }
        record.state = CommandAttemptState::Failed { message };
        record.remove_at = Some(now_ms() + TERMINAL_RETENTION_MS);
        record.cancel = None;
    }

    fn expire_command_attempt(&self, attempt_id: &str) {
        let mut attempts = lock(&self.command_attempts);
        let Some(record) = attempts.get_mut(attempt_id) else {
            return;
        };
        if !matches!(&record.state, CommandAttemptState::Pending { .. }) || record.persisting {
            return;
        }
        record.state = CommandAttemptState::Expired;
        record.remove_at = Some(now_ms() + TERMINAL_RETENTION_MS);
        record.cancel = None;
    }

    fn command_message(&self, attempt_id: &str) -> String {
        let attempts = lock(&self.command_attempts);
        match attempts.get(attempt_id).map(|record| &record.state) {
            Some(CommandAttemptState::Pending {
                message: Some(message),
            }) => message.clone(),
            _ => String::new(),
        }
    }

    fn settle_command_attempt(&self, attempt_id: &str, credential: String) {
        let (integration_id, label) = {
            let mut attempts = lock(&self.command_attempts);
            let Some(record) = attempts.get_mut(attempt_id) else {
                return;
            };
            if !matches!(&record.state, CommandAttemptState::Pending { .. }) || record.persisting {
                return;
            }
            record.persisting = true;
            record.cancel = None;
            (record.integration_id.clone(), record.label.clone())
        };
        let integration = match self.require_integration(&integration_id) {
            Ok(integration) => integration,
            Err(error) => {
                self.record_command_settlement(attempt_id, Err(error));
                return;
            }
        };
        let result = self.create_credential(
            &integration,
            label,
            CredentialValue::Key {
                key: credential,
                metadata: None,
            },
        );
        self.record_command_settlement(attempt_id, result.map(|_| ()));
    }

    fn record_command_settlement(&self, attempt_id: &str, result: Result<(), KernelError>) {
        let mut attempts = lock(&self.command_attempts);
        let Some(record) = attempts.get_mut(attempt_id) else {
            return;
        };
        record.persisting = false;
        record.remove_at = Some(now_ms() + TERMINAL_RETENTION_MS);
        record.state = match result {
            Ok(()) => CommandAttemptState::Complete,
            Err(error) => CommandAttemptState::Failed {
                message: error.to_string(),
            },
        };
    }
}

/// OAuth 尝试状态；当前目录不生成 OAuth 方法，因此状态结构仅为后续提供方实现预留。
struct OAuthAttemptRecord {
    integration_id: String,
    _label: Option<String>,
    mode: OAuthMode,
    completing: bool,
    persisting: bool,
    state: OAuthAttemptState,
    time: AttemptTime,
    remove_at: Option<u64>,
}

#[allow(dead_code)]
enum OAuthAttemptState {
    Pending,
    Complete,
    Failed { message: String },
    Expired,
}

struct CommandAttemptRecord {
    integration_id: String,
    label: Option<String>,
    state: CommandAttemptState,
    time: AttemptTime,
    remove_at: Option<u64>,
    persisting: bool,
    cancel: Option<oneshot::Sender<()>>,
}

enum CommandAttemptState {
    Pending { message: Option<String> },
    Complete,
    Failed { message: String },
    Expired,
}

enum CommandExit {
    Cancelled,
    Expired,
    Exited(std::io::Result<std::process::ExitStatus>),
}

async fn run_command_attempt(
    service: IntegrationService,
    program: String,
    args: Vec<String>,
    attempt_id: String,
    mut cancel: oneshot::Receiver<()>,
    time: AttemptTime,
) {
    let spawned = tokio::process::Command::new(&program)
        .args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn();
    let mut child = match spawned {
        Ok(child) => child,
        Err(error) => {
            service.fail_command_attempt(&attempt_id, error.to_string());
            return;
        }
    };
    let stderr_task = child.stderr.take().map(|stderr| {
        tokio::spawn(read_command_stderr(
            service.command_attempts.clone(),
            attempt_id.clone(),
            stderr,
        ))
    });
    let stdout_task = child.stdout.take().map(|mut stdout| {
        tokio::spawn(async move {
            let mut output = Vec::new();
            let _ = stdout.read_to_end(&mut output).await;
            output
        })
    });
    let remaining = time.expires.saturating_sub(now_ms());
    let outcome = tokio::select! {
        biased;
        _ = &mut cancel => CommandExit::Cancelled,
        _ = tokio::time::sleep(Duration::from_millis(remaining)) => CommandExit::Expired,
        status = child.wait() => CommandExit::Exited(status),
    };
    match outcome {
        CommandExit::Cancelled => {
            let _ = child.kill().await;
            if let Some(task) = stderr_task {
                task.abort();
            }
            if let Some(task) = stdout_task {
                task.abort();
            }
        }
        CommandExit::Expired => {
            let _ = child.kill().await;
            if let Some(task) = stderr_task {
                task.abort();
            }
            if let Some(task) = stdout_task {
                task.abort();
            }
            service.expire_command_attempt(&attempt_id);
        }
        CommandExit::Exited(status) => {
            if let Some(task) = stderr_task {
                let _ = task.await;
            }
            let output = match stdout_task {
                Some(task) => task.await.unwrap_or_default(),
                None => Vec::new(),
            };
            match status {
                Ok(status) if status.success() => {
                    let credential = String::from_utf8_lossy(&output).trim().to_owned();
                    if credential.is_empty() {
                        service.fail_command_attempt(
                            &attempt_id,
                            "Authentication command returned no credential".to_owned(),
                        );
                        return;
                    }
                    service.settle_command_attempt(&attempt_id, credential);
                }
                Ok(status) => {
                    let code = status
                        .code()
                        .map_or_else(|| "null".to_owned(), |code| code.to_string());
                    let message = service.command_message(&attempt_id).trim().to_owned();
                    let message = if message.is_empty() {
                        format!("Authentication command exited {code}")
                    } else {
                        message
                    };
                    service.fail_command_attempt(&attempt_id, message);
                }
                Err(error) => {
                    service.fail_command_attempt(&attempt_id, error.to_string());
                }
            }
        }
    }
}

async fn read_command_stderr(
    attempts: Arc<Mutex<HashMap<String, CommandAttemptRecord>>>,
    attempt_id: String,
    stderr: tokio::process::ChildStderr,
) {
    let mut reader = tokio::io::BufReader::new(stderr);
    let mut line = Vec::new();
    loop {
        line.clear();
        match reader.read_until(b'\n', &mut line).await {
            Ok(0) | Err(_) => break,
            Ok(_) => {
                let chunk = String::from_utf8_lossy(&line);
                let mut guard = lock(&attempts);
                let Some(record) = guard.get_mut(&attempt_id) else {
                    break;
                };
                if let CommandAttemptState::Pending { message } = &mut record.state {
                    message.get_or_insert_with(String::new).push_str(&chunk);
                }
            }
        }
    }
}

fn policies(info: &ConfigInfo) -> Vec<PolicyInfo> {
    info.policies.clone().unwrap_or_default()
}

/// 通配符匹配：`*` 匹配任意长度字符序列。
fn wildcard_match(text: &str, pattern: &str) -> bool {
    let text: Vec<char> = text.chars().collect();
    let pattern: Vec<char> = pattern.chars().collect();
    let (mut text_index, mut pattern_index) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while text_index < text.len() {
        if pattern_index < pattern.len()
            && (pattern[pattern_index] == '?' || pattern[pattern_index] == text[text_index])
        {
            text_index += 1;
            pattern_index += 1;
        } else if pattern_index < pattern.len() && pattern[pattern_index] == '*' {
            star = Some((pattern_index, text_index));
            pattern_index += 1;
        } else if let Some((star_pattern, star_text)) = star {
            pattern_index = star_pattern + 1;
            text_index = star_text + 1;
            star = Some((star_pattern, star_text + 1));
        } else {
            return false;
        }
    }
    while pattern_index < pattern.len() && pattern[pattern_index] == '*' {
        pattern_index += 1;
    }
    pattern_index == pattern.len()
}

fn is_mcp(integration: &IntegrationInfo) -> bool {
    integration
        .metadata
        .as_ref()
        .and_then(|metadata| metadata.get("source"))
        .and_then(Value::as_str)
        == Some("mcp")
}

fn project(integration: &IntegrationInfo, saved: &[CredentialEntry]) -> IntegrationInfo {
    let mut connections: Vec<IntegrationConnection> = saved
        .iter()
        .filter(|entry| entry.integration_id == integration.id)
        .map(|entry| IntegrationConnection::Credential {
            id: entry.id.clone(),
            label: entry.label.clone(),
            method: connection_method(&entry.value),
            status: None,
        })
        .collect();
    for method in &integration.methods {
        let IntegrationMethod::Env { names } = method else {
            continue;
        };
        for name in names {
            if std::env::var(name).is_ok_and(|value| !value.is_empty()) {
                connections.push(IntegrationConnection::Env {
                    name: name.clone(),
                    status: None,
                });
            }
        }
    }
    IntegrationInfo {
        id: integration.id.clone(),
        name: integration.name.clone(),
        metadata: integration.metadata.clone(),
        methods: integration.methods.clone(),
        connections,
    }
}

fn connection_method(value: &CredentialValue) -> ConnectionMethod {
    match value {
        CredentialValue::OAuth { .. } => ConnectionMethod::OAuth,
        CredentialValue::Key { .. } => ConnectionMethod::Key,
        CredentialValue::External { .. } => ConnectionMethod::External,
    }
}

fn answer_error(
    form: Option<&[FormField]>,
    answer: &FormAnswer,
    method: Option<&str>,
) -> Option<String> {
    if let Some(form) = form {
        return validate_fields(form).or_else(|| validate_answer(form, answer));
    }
    if let Some(method) = method {
        if !answer.is_empty() {
            return Some(format!("{method} method does not accept a form answer"));
        }
    }
    None
}

fn answer_metadata(answer: &FormAnswer) -> Option<BTreeMap<String, Value>> {
    if answer.is_empty() {
        return None;
    }
    Some(
        answer
            .iter()
            .map(|(key, value)| (key.clone(), form_value_to_json(value)))
            .collect(),
    )
}

fn form_value_to_json(value: &FormValue) -> Value {
    match value {
        FormValue::String(value) => Value::String(value.clone()),
        FormValue::Number(value) => serde_json::Number::from_f64(*value)
            .map(Value::Number)
            .unwrap_or(Value::Null),
        FormValue::Bool(value) => Value::Bool(*value),
        FormValue::Strings(values) => {
            Value::Array(values.iter().cloned().map(Value::String).collect())
        }
    }
}

fn validate_fields(fields: &[FormField]) -> Option<String> {
    if fields.is_empty() {
        return Some("Form must have at least one field".to_owned());
    }
    let mut keys: HashSet<&str> = HashSet::new();
    let mut earlier: BTreeMap<&str, &FormField> = BTreeMap::new();
    for field in fields {
        let key = field_key(field);
        if !keys.insert(key) {
            return Some(format!("Duplicate form field key: {key}"));
        }
        if matches!(field, FormField::External { .. }) {
            continue;
        }
        for condition in field_when(field) {
            let Some(target) = earlier.get(condition.key.as_str()) else {
                return Some(format!(
                    "Form field condition must reference an earlier field: {key} -> {}",
                    condition.key
                ));
            };
            if let Some(error) = validate_when(condition, target) {
                return Some(format!("{error}: {key} -> {}", condition.key));
            }
        }
        earlier.insert(key, field);
    }
    None
}

fn validate_when(condition: &FormWhen, target: &FormField) -> Option<&'static str> {
    match target {
        FormField::Boolean { .. } => {
            if !matches!(condition.value, FormWhenValue::Bool(_)) {
                return Some("Form field condition value must be a boolean");
            }
        }
        FormField::Number { .. } | FormField::Integer { .. } => {
            if !matches!(condition.value, FormWhenValue::Number(_)) {
                return Some("Form field condition value must be a number");
            }
        }
        FormField::String { .. } | FormField::Multiselect { .. } => {
            let FormWhenValue::String(expected) = &condition.value else {
                return Some("Form field condition value must be a string");
            };
            let (closed, options): (bool, Option<&[FormOption]>) = match target {
                FormField::String {
                    options, custom, ..
                } => (
                    options.is_some() && !custom.unwrap_or(false),
                    options.as_deref(),
                ),
                FormField::Multiselect {
                    options, custom, ..
                } => (!custom.unwrap_or(false), Some(options.as_slice())),
                _ => (false, None),
            };
            if closed
                && !options
                    .is_some_and(|options| options.iter().any(|option| option.value == *expected))
            {
                return Some("Form field condition value must be one of the field's options");
            }
        }
        FormField::External { .. } => {}
    }
    None
}

fn validate_answer(fields: &[FormField], answer: &FormAnswer) -> Option<String> {
    for key in answer.keys() {
        if !fields.iter().any(|field| field_key(field) == key) {
            return Some(format!("Unknown form field: {key}"));
        }
    }
    for field in fields {
        let key = field_key(field);
        let value = answer.get(key);
        if matches!(field, FormField::External { .. }) {
            if !matches!(value, Some(FormValue::Bool(true))) {
                return Some(format!("External form field must be acknowledged: {key}"));
            }
            continue;
        }
        let active = is_active(field, answer);
        let Some(value) = value else {
            if field_required(field) && active {
                return Some(format!("Missing required form field: {key}"));
            }
            continue;
        };
        if !active {
            return Some(format!("Form field is not active: {key}"));
        }
        if let Some(error) = validate_field(field, value) {
            return Some(error);
        }
    }
    None
}

fn is_active(field: &FormField, answer: &FormAnswer) -> bool {
    field_when(field).iter().all(|condition| {
        let Some(value) = answer.get(&condition.key) else {
            return false;
        };
        let hit = match value {
            FormValue::Strings(items) => match &condition.value {
                FormWhenValue::String(expected) => items.iter().any(|item| item == expected),
                _ => false,
            },
            FormValue::String(value) => {
                matches!(&condition.value, FormWhenValue::String(expected) if expected == value)
            }
            FormValue::Bool(value) => {
                matches!(&condition.value, FormWhenValue::Bool(expected) if expected == value)
            }
            FormValue::Number(value) => {
                matches!(&condition.value, FormWhenValue::Number(expected) if expected == value)
            }
        };
        match condition.op {
            FormWhenOp::Eq => hit,
            FormWhenOp::Neq => !hit,
        }
    })
}

fn validate_field(field: &FormField, value: &FormValue) -> Option<String> {
    match field {
        FormField::String {
            key,
            required,
            min_length,
            max_length,
            pattern,
            format,
            options,
            custom,
            ..
        } => {
            let FormValue::String(value) = value else {
                return Some(format!("Expected string for form field: {key}"));
            };
            let length = value.encode_utf16().count();
            if required.unwrap_or(false) && length == 0 {
                return Some(format!("Missing required form field: {key}"));
            }
            if let Some(min) = min_length {
                if length < *min as usize {
                    return Some(format!("Form field is too short: {key}"));
                }
            }
            if let Some(max) = max_length {
                if length > *max as usize {
                    return Some(format!("Form field is too long: {key}"));
                }
            }
            if let Some(pattern) = pattern {
                match Regex::new(pattern) {
                    Ok(regex) => {
                        if !regex.is_match(value) {
                            return Some(format!("Form field does not match pattern: {key}"));
                        }
                    }
                    Err(_) => {
                        return Some(format!("Form field has invalid pattern: {key}"));
                    }
                }
            }
            match format {
                Some(FormStringFormat::Email) if !is_email(value) => {
                    return Some(format!("Expected email for form field: {key}"));
                }
                Some(FormStringFormat::Uri) if !is_uri(value) => {
                    return Some(format!("Expected URI for form field: {key}"));
                }
                Some(FormStringFormat::Date) if !is_date(value) => {
                    return Some(format!("Expected date for form field: {key}"));
                }
                Some(FormStringFormat::DateTime) if !is_date_time(value) => {
                    return Some(format!("Expected date-time for form field: {key}"));
                }
                _ => {}
            }
            if let Some(options) = options {
                if !custom.unwrap_or(false) && !options.iter().any(|option| option.value == *value)
                {
                    return Some(format!("Invalid option for form field: {key}"));
                }
            }
            None
        }
        FormField::Number {
            key,
            minimum,
            maximum,
            ..
        }
        | FormField::Integer {
            key,
            minimum,
            maximum,
            ..
        } => {
            let FormValue::Number(value) = value else {
                return Some(format!("Expected number for form field: {key}"));
            };
            if !value.is_finite() {
                return Some(format!("Expected number for form field: {key}"));
            }
            if matches!(field, FormField::Integer { .. }) && value.fract() != 0.0 {
                return Some(format!("Expected integer for form field: {key}"));
            }
            if let Some(min) = minimum {
                if value < min {
                    return Some(format!("Form field is too small: {key}"));
                }
            }
            if let Some(max) = maximum {
                if value > max {
                    return Some(format!("Form field is too large: {key}"));
                }
            }
            None
        }
        FormField::Boolean { key, .. } => match value {
            FormValue::Bool(_) => None,
            _ => Some(format!("Expected boolean for form field: {key}")),
        },
        FormField::Multiselect {
            key,
            required,
            min_items,
            max_items,
            options,
            custom,
            ..
        } => {
            let FormValue::Strings(items) = value else {
                return Some(format!("Expected string array for form field: {key}"));
            };
            if required.unwrap_or(false) && items.is_empty() {
                return Some(format!("Missing required form field: {key}"));
            }
            if let Some(min) = min_items {
                if items.len() < *min as usize {
                    return Some(format!("Too few selections for form field: {key}"));
                }
            }
            if let Some(max) = max_items {
                if items.len() > *max as usize {
                    return Some(format!("Too many selections for form field: {key}"));
                }
            }
            if !custom.unwrap_or(false)
                && items
                    .iter()
                    .any(|item| !options.iter().any(|option| option.value == *item))
            {
                return Some(format!("Invalid option for form field: {key}"));
            }
            None
        }
        FormField::External { .. } => None,
    }
}

fn field_key(field: &FormField) -> &str {
    match field {
        FormField::String { key, .. }
        | FormField::Number { key, .. }
        | FormField::Integer { key, .. }
        | FormField::Boolean { key, .. }
        | FormField::Multiselect { key, .. }
        | FormField::External { key, .. } => key,
    }
}

fn field_when(field: &FormField) -> &[FormWhen] {
    match field {
        FormField::String { when, .. }
        | FormField::Number { when, .. }
        | FormField::Integer { when, .. }
        | FormField::Boolean { when, .. }
        | FormField::Multiselect { when, .. } => when.as_deref().unwrap_or(&[]),
        FormField::External { .. } => &[],
    }
}

fn field_required(field: &FormField) -> bool {
    match field {
        FormField::String { required, .. }
        | FormField::Number { required, .. }
        | FormField::Integer { required, .. }
        | FormField::Boolean { required, .. }
        | FormField::Multiselect { required, .. } => required.unwrap_or(false),
        FormField::External { .. } => true,
    }
}

fn is_email(value: &str) -> bool {
    let Some((user, host)) = value.split_once('@') else {
        return false;
    };
    if user.is_empty() || user.chars().any(|ch| ch.is_whitespace() || ch == '@') {
        return false;
    }
    if host.chars().any(|ch| ch.is_whitespace() || ch == '@') {
        return false;
    }
    let Some((before, after)) = host.rsplit_once('.') else {
        return false;
    };
    !before.is_empty() && !after.is_empty()
}

fn is_uri(value: &str) -> bool {
    let Some((scheme, rest)) = value.split_once(':') else {
        return false;
    };
    let mut chars = scheme.chars();
    let valid_scheme = chars.next().is_some_and(|ch| ch.is_ascii_alphabetic())
        && chars.all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '+' | '-' | '.'));
    if !valid_scheme || rest.is_empty() {
        return false;
    }
    if let Some(after) = rest.strip_prefix("//") {
        let authority = after.split(['/', '?', '#']).next().unwrap_or("");
        return !authority.is_empty() || scheme.eq_ignore_ascii_case("file");
    }
    true
}

fn is_date(value: &str) -> bool {
    let Some((year, rest)) = value.split_once('-') else {
        return false;
    };
    let Some((month, day)) = rest.split_once('-') else {
        return false;
    };
    let (Some(year), Some(month), Some(day)) = (
        parse_digits(year, 4),
        parse_digits(month, 2),
        parse_digits(day, 2),
    ) else {
        return false;
    };
    (1..=12).contains(&month) && day >= 1 && day <= days_in_month(year, month)
}

fn parse_digits(text: &str, length: usize) -> Option<i64> {
    if text.len() == length && text.bytes().all(|byte| byte.is_ascii_digit()) {
        text.parse().ok()
    } else {
        None
    }
}

fn days_in_month(year: i64, month: i64) -> i64 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => 0,
    }
}

fn is_leap_year(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn is_date_time(value: &str) -> bool {
    let value = value.trim();
    let (date, rest) = value
        .split_once(['T', 't'])
        .or_else(|| value.split_once(' '))
        .unwrap_or((value, ""));
    if !is_date(date) {
        return false;
    }
    if rest.is_empty() {
        return true;
    }
    let rest = rest.strip_suffix(['Z', 'z']).unwrap_or(rest);
    let rest = if let Some((time, offset)) = split_zone_offset(rest) {
        if !is_zone_offset(offset) {
            return false;
        }
        time
    } else {
        rest
    };
    let mut fields = rest.split(':');
    let (Some(hour), Some(minute)) = (
        fields.next().and_then(|field| parse_digits(field, 2)),
        fields.next().and_then(|field| parse_digits(field, 2)),
    ) else {
        return false;
    };
    let valid_second = match fields.next() {
        None => true,
        Some(seconds) => {
            let seconds = seconds.split('.').next().unwrap_or(seconds);
            parse_digits(seconds, 2).is_some_and(|second| (0..=59).contains(&second))
        }
    };
    (0..=23).contains(&hour)
        && (0..=59).contains(&minute)
        && valid_second
        && fields.next().is_none()
}

fn split_zone_offset(time: &str) -> Option<(&str, &str)> {
    let index = time.rfind(['+', '-'])?;
    Some((&time[..index], &time[index..]))
}

fn is_zone_offset(offset: &str) -> bool {
    let bytes = offset.as_bytes();
    if bytes.len() != 6 || !matches!(bytes[0], b'+' | b'-') || bytes[3] != b':' {
        return false;
    }
    parse_digits(&offset[1..3], 2).is_some_and(|hour| (0..=23).contains(&hour))
        && parse_digits(&offset[4..6], 2).is_some_and(|minute| (0..=59).contains(&minute))
}

fn default_message(message: &str, fallback: &str) -> String {
    if message.is_empty() {
        fallback.to_owned()
    } else {
        message.to_owned()
    }
}

fn now_ms() -> u64 {
    now_millis().max(0) as u64
}

fn authorization(message: impl Into<String>) -> KernelError {
    KernelError::IntegrationAuthorization {
        message: message.into(),
    }
}

fn attempt_not_found(attempt_id: &str) -> KernelError {
    KernelError::IntegrationAttemptNotFound {
        message: format!("OAuth attempt not found: {attempt_id}"),
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}
