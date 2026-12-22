// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 服务端启动配置：JSON 配置文件 + 环境变量覆盖。
//!
//! 配置文件里的 `{env:VAR}` 与 `{file:path}` 会在解析前替换为对应值，
//! 便于把密钥留给环境变量或独立文件；环境变量覆盖优先级高于配置文件。

use std::collections::BTreeMap;
use std::env;
use std::fmt;
use std::path::{Path, PathBuf};

use kernel::{KernelConfig, ModelRef, ProviderConfig, ProviderId};
use serde::Deserialize;

/// 未配置 host 时只监听本机回环地址。
pub const DEFAULT_HOST: &str = "127.0.0.1";
/// 未配置 port 时的默认监听端口。
pub const DEFAULT_PORT: u16 = 4096;

/// 服务端运行配置：监听地址、访问认证与内核启动配置。
#[derive(Clone, Debug)]
pub struct ServerConfig {
    pub host: String,
    pub port: u16,
    /// 可选的访问密码；未配置时不启用认证。
    pub password: Option<String>,
    /// 除内置规则外额外允许的 CORS 来源。
    pub cors: Vec<String>,
    pub kernel: KernelConfig,
}

impl ServerConfig {
    /// 传给 `TcpListener::bind` 的监听地址。
    pub fn address(&self) -> String {
        format!("{}:{}", self.host, self.port)
    }
}

/// 配置读取或解析失败。
#[derive(Debug)]
pub struct ConfigError(String);

impl ConfigError {
    fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ConfigError {}

#[derive(Debug, Default, Deserialize)]
struct FileConfig {
    #[serde(default)]
    host: Option<String>,
    #[serde(default)]
    port: Option<u16>,
    #[serde(default)]
    password: Option<String>,
    #[serde(default)]
    cors: Vec<String>,
    #[serde(default)]
    workspace_root: Option<PathBuf>,
    #[serde(default)]
    database: Option<PathBuf>,
    #[serde(default)]
    system_prompt: Option<String>,
    #[serde(default)]
    max_steps: Option<usize>,
    #[serde(default)]
    default_model: Option<ModelRef>,
    #[serde(default)]
    providers: BTreeMap<String, ProviderEntry>,
}

#[derive(Debug, Deserialize)]
struct ProviderEntry {
    base_url: String,
    #[serde(default)]
    api_key: Option<String>,
    #[serde(default)]
    api_key_file: Option<PathBuf>,
}

/// 读取配置：显式路径优先，其次 `VULKARS_CONFIG`，最后
/// `~/.config/vulkars/config.json`；默认文件不存在时视为空配置，
/// 完全由环境变量提供。
pub fn load(explicit: Option<&Path>) -> Result<ServerConfig, ConfigError> {
    let path = resolve_config_path(explicit)?;
    match path {
        Some(path) => read_file(&path),
        None => build(FileConfig::default(), None),
    }
}

fn resolve_config_path(explicit: Option<&Path>) -> Result<Option<PathBuf>, ConfigError> {
    if let Some(path) = explicit {
        return Ok(Some(resolve_declared_path(path.to_path_buf(), None)?));
    }
    if let Some(raw) = env_nonempty("VULKARS_CONFIG") {
        return Ok(Some(resolve_path(&raw, None)?));
    }
    let default = home_dir()?.join(".config/vulkars/config.json");
    if default.exists() {
        return Ok(Some(default));
    }
    Ok(None)
}

fn read_file(path: &Path) -> Result<ServerConfig, ConfigError> {
    let raw = std::fs::read_to_string(path)
        .map_err(|error| ConfigError::new(format!("read config {}: {error}", path.display())))?;
    let base_dir = path.parent().filter(|dir| !dir.as_os_str().is_empty());
    let text = substitute(&raw, base_dir)?;
    let file: FileConfig = serde_json::from_str(&text)
        .map_err(|error| ConfigError::new(format!("parse config {}: {error}", path.display())))?;
    build(file, base_dir)
}

/// 把 `{env:NAME}` 与 `{file:path}` 替换成转义后的字符串内容。
fn substitute(text: &str, base_dir: Option<&Path>) -> Result<String, ConfigError> {
    let mut output = String::with_capacity(text.len());
    let mut rest = text;
    loop {
        let Some((start, kind)) = next_token(rest) else {
            output.push_str(rest);
            return Ok(output);
        };
        output.push_str(&rest[..start]);
        let tail = &rest[start..];
        let Some(end) = tail.find('}') else {
            output.push_str(tail);
            return Ok(output);
        };
        let token = &tail[..=end];
        let inner = &token[kind.len()..token.len() - 1];
        let value = match kind {
            ENV_TOKEN => env::var(inner).unwrap_or_default(),
            FILE_TOKEN => {
                let path = resolve_path(inner, base_dir)?;
                std::fs::read_to_string(&path)
                    .map_err(|error| {
                        ConfigError::new(format!("read {} for {token}: {error}", path.display()))
                    })?
                    .trim()
                    .to_owned()
            }
            _ => unreachable!("next_token only returns env or file tokens"),
        };
        output.push_str(&escape_json_content(&value));
        rest = &tail[token.len()..];
    }
}

const ENV_TOKEN: &str = "{env:";
const FILE_TOKEN: &str = "{file:";

/// 找到最早出现的占位符起点，返回偏移与占位符前缀。
fn next_token(text: &str) -> Option<(usize, &'static str)> {
    [ENV_TOKEN, FILE_TOKEN]
        .into_iter()
        .filter_map(|kind| text.find(kind).map(|index| (index, kind)))
        .min_by_key(|(index, _)| *index)
}

fn escape_json_content(value: &str) -> String {
    let quoted = serde_json::to_string(value).expect("serializing a string cannot fail");
    quoted[1..quoted.len() - 1].to_owned()
}

fn build(file: FileConfig, base_dir: Option<&Path>) -> Result<ServerConfig, ConfigError> {
    let defaults = KernelConfig::default();
    let FileConfig {
        host,
        port,
        password,
        cors,
        workspace_root,
        database,
        system_prompt,
        max_steps,
        default_model,
        providers: provider_entries,
    } = file;

    let host = env_nonempty("VULKARS_HOST")
        .or(host)
        .unwrap_or_else(|| DEFAULT_HOST.to_owned());
    let port = env_port()?.or(port).unwrap_or(DEFAULT_PORT);
    let password = env_nonempty("VULKARS_PASSWORD")
        .or_else(|| env_nonempty("VULKARA_PASSWORD"))
        .or(password);
    let workspace_root = match env_path("VULKARS_WORKSPACE_ROOT")? {
        Some(path) => Some(path),
        None => workspace_root
            .map(|path| resolve_declared_path(path, base_dir))
            .transpose()?,
    };
    let database_path = match env_path("VULKARS_DATABASE")? {
        Some(path) => Some(path),
        None => database
            .map(|path| resolve_declared_path(path, base_dir))
            .transpose()?,
    };
    let system_prompt = env_nonempty("VULKARS_SYSTEM_PROMPT")
        .or(system_prompt)
        .unwrap_or(defaults.system_prompt);
    let max_steps = env_usize("VULKARS_MAX_STEPS")?
        .or(max_steps)
        .unwrap_or(defaults.max_steps);

    let mut providers = Vec::with_capacity(provider_entries.len());
    for (id, entry) in provider_entries {
        providers.push(provider_config(id, entry, base_dir)?);
    }
    apply_env_provider(&mut providers)?;

    let default_model = default_model_from_env(&providers, default_model)?;
    validate(&providers, default_model.as_ref())?;

    let config_directory = workspace_root
        .clone()
        .or_else(|| base_dir.map(Path::to_path_buf))
        .or_else(|| env::current_dir().ok());
    Ok(ServerConfig {
        host,
        port,
        password,
        cors,
        kernel: KernelConfig {
            providers,
            default_model,
            system_prompt,
            max_steps,
            workspace_root,
            database_path,
            config_directory,
            config_global_directory: None,
            home_directory: None,
        },
    })
}

fn provider_config(
    id: String,
    entry: ProviderEntry,
    base_dir: Option<&Path>,
) -> Result<ProviderConfig, ConfigError> {
    let api_key = match entry.api_key.filter(|key| !key.trim().is_empty()) {
        Some(key) => Some(key),
        None => match entry.api_key_file {
            Some(path) => {
                let path = resolve_declared_path(path, base_dir)?;
                let key = std::fs::read_to_string(&path)
                    .map_err(|error| {
                        ConfigError::new(format!("read api key file {}: {error}", path.display()))
                    })?
                    .trim()
                    .to_owned();
                (!key.is_empty()).then_some(key)
            }
            None => None,
        },
    };
    Ok(ProviderConfig {
        id: ProviderId::new(id),
        base_url: entry.base_url,
        api_key,
    })
}

fn apply_env_provider(providers: &mut Vec<ProviderConfig>) -> Result<(), ConfigError> {
    let Some(provider_id) = env_nonempty("VULKARS_PROVIDER") else {
        // 未指定覆盖目标时忽略这些变量，避免与配置文件里的 `{env:...}` 占位符冲突。
        return Ok(());
    };
    let base_url = env_nonempty("VULKARS_BASE_URL");
    let api_key = env_nonempty("VULKARS_API_KEY");

    if let Some(existing) = providers
        .iter_mut()
        .find(|provider| provider.id.as_str() == provider_id)
    {
        if let Some(base_url) = base_url {
            existing.base_url = base_url;
        }
        if let Some(api_key) = api_key {
            existing.api_key = Some(api_key);
        }
        return Ok(());
    }

    let base_url = base_url.ok_or_else(|| {
        ConfigError::new(format!(
            "VULKARS_PROVIDER={provider_id} requires VULKARS_BASE_URL"
        ))
    })?;
    providers.push(ProviderConfig {
        id: ProviderId::new(provider_id),
        base_url,
        api_key,
    });
    Ok(())
}

fn default_model_from_env(
    providers: &[ProviderConfig],
    configured: Option<ModelRef>,
) -> Result<Option<ModelRef>, ConfigError> {
    let Some(model) = env_nonempty("VULKARS_MODEL") else {
        return Ok(configured);
    };
    let provider = env_nonempty("VULKARS_PROVIDER")
        .or_else(|| configured.as_ref().map(|item| item.provider.to_string()))
        .or_else(|| (providers.len() == 1).then(|| providers[0].id.to_string()))
        .ok_or_else(|| {
            ConfigError::new("VULKARS_MODEL requires VULKARS_PROVIDER or default_model in config")
        })?;
    Ok(Some(ModelRef::new(provider, model)))
}

fn validate(
    providers: &[ProviderConfig],
    default_model: Option<&ModelRef>,
) -> Result<(), ConfigError> {
    for provider in providers {
        if provider.base_url.trim().is_empty() {
            return Err(ConfigError::new(format!(
                "provider `{}` has an empty base_url",
                provider.id
            )));
        }
    }
    if let Some(model) = default_model {
        if !providers
            .iter()
            .any(|provider| provider.id == model.provider)
        {
            return Err(ConfigError::new(format!(
                "default model provider `{}` is not configured",
                model.provider
            )));
        }
    }
    Ok(())
}

fn env_nonempty(name: &str) -> Option<String> {
    env::var(name).ok().filter(|value| !value.trim().is_empty())
}

fn env_port() -> Result<Option<u16>, ConfigError> {
    let Some(raw) = env_nonempty("VULKARS_PORT") else {
        return Ok(None);
    };
    raw.parse::<u16>()
        .map(Some)
        .map_err(|_| ConfigError::new(format!("invalid VULKARS_PORT: {raw}")))
}

fn env_usize(name: &str) -> Result<Option<usize>, ConfigError> {
    let Some(raw) = env_nonempty(name) else {
        return Ok(None);
    };
    raw.parse::<usize>()
        .map(Some)
        .map_err(|_| ConfigError::new(format!("invalid {name}: {raw}")))
}

fn env_path(name: &str) -> Result<Option<PathBuf>, ConfigError> {
    match env_nonempty(name) {
        Some(raw) => Ok(Some(resolve_path(&raw, None)?)),
        None => Ok(None),
    }
}

fn resolve_declared_path(path: PathBuf, base_dir: Option<&Path>) -> Result<PathBuf, ConfigError> {
    resolve_path(&path.to_string_lossy(), base_dir)
}

fn resolve_path(raw: &str, base_dir: Option<&Path>) -> Result<PathBuf, ConfigError> {
    if let Some(rest) = raw.strip_prefix("~/").or_else(|| raw.strip_prefix("~\\")) {
        return Ok(home_dir()?.join(rest));
    }
    if raw == "~" {
        return home_dir();
    }
    let path = PathBuf::from(raw);
    if path.is_absolute() {
        return Ok(path);
    }
    Ok(match base_dir {
        Some(dir) => dir.join(path),
        None => path,
    })
}

fn home_dir() -> Result<PathBuf, ConfigError> {
    env::var_os("HOME")
        .or_else(|| env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .ok_or_else(|| ConfigError::new("cannot resolve home directory"))
}
