// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 发布目录注册表访问（对应 TS `packages/server/src/registry.ts`）。
//!
//! 注册表地址与自签 CA 由部署环境配置（`VULKARA_REGISTRY_URL` / `VULKARA_REGISTRY_CA`）。
//! 目录答案缓存一分钟，过期后用 ETag 条件请求；离线或未配置时目录接口回退为空列表，
//! README 接口返回错误由调用方转成「未找到」。

use std::path::Path;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use protocol::plugin::{
    ManifestRuntime, PluginDisplay, PluginLocalEntry, PluginLocalVersion,
};
use serde::Deserialize;

use crate::VkxError;

const CATALOG_FRESH: Duration = Duration::from_secs(60);

struct Cache {
    url: String,
    ca: String,
    at: Instant,
    etag: Option<String>,
    entries: Vec<PluginLocalEntry>,
}

fn cache() -> &'static Mutex<Option<Cache>> {
    static CACHE: OnceLock<Mutex<Option<Cache>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

#[derive(Deserialize)]
struct RegistryCatalog {
    plugins: Vec<RegistryEntry>,
}

#[derive(Deserialize)]
struct RegistryEntry {
    id: String,
    #[serde(default)]
    display: Option<PluginDisplay>,
    #[serde(default)]
    runtime: Option<ManifestRuntime>,
    versions: Vec<RegistryVersion>,
}

#[derive(Deserialize)]
struct RegistryVersion {
    version: String,
    file: String,
    url: String,
    sha256: String,
    size: u64,
}

fn settings() -> (String, String) {
    let url = std::env::var("VULKARA_REGISTRY_URL")
        .map(|value| value.trim().to_owned())
        .unwrap_or_default();
    let ca = std::env::var("VULKARA_REGISTRY_CA")
        .map(|value| value.trim().to_owned())
        .unwrap_or_default();
    (url, ca)
}

/// 注册表发布的目录；未配置注册表时返回空列表。
pub async fn catalog() -> Result<Vec<PluginLocalEntry>, VkxError> {
    let (url, ca) = settings();
    if url.is_empty() {
        return Ok(Vec::new());
    }
    let hit = cache().lock().ok().and_then(|guard| {
        guard
            .as_ref()
            .and_then(|cached| cached.snapshot(&url, &ca))
    });
    if let Some((at, _, entries)) = &hit {
        if at.elapsed() < CATALOG_FRESH {
            return Ok(entries.clone());
        }
    }
    let base = reqwest::Url::parse(&url)
        .map_err(|error| VkxError::Invalid(error.to_string()))?;
    let target = base
        .join("/api/v1/catalog")
        .map_err(|error| VkxError::Invalid(error.to_string()))?;
    let client = build_client(&ca)?;
    let mut request = client
        .get(target)
        .header(reqwest::header::ACCEPT, "application/json")
        .header(reqwest::header::ACCEPT_ENCODING, "identity");
    if let Some((_, Some(etag), _)) = &hit {
        request = request.header(reqwest::header::IF_NONE_MATCH, etag);
    }
    let response = request
        .send()
        .await
        .map_err(|error| VkxError::Invalid(error.to_string()))?;
    let status = response.status();
    if status.as_u16() == 304 && hit.is_some() {
        if let Ok(mut guard) = cache().lock() {
            if let Some(cached) = guard.as_mut() {
                if cached.url == url && cached.ca == ca {
                    cached.at = Instant::now();
                    return Ok(cached.entries.clone());
                }
            }
        }
        return Ok(hit.map(|(_, _, entries)| entries).unwrap_or_default());
    }
    if !status.is_success() {
        return Err(VkxError::Invalid(format!(
            "The registry answered {} for its catalog.",
            status.as_u16()
        )));
    }
    let etag = response
        .headers()
        .get("etag")
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    let parsed: RegistryCatalog = response
        .json()
        .await
        .map_err(|error| VkxError::Invalid(error.to_string()))?;
    let entries: Vec<PluginLocalEntry> = parsed
        .plugins
        .into_iter()
        .map(|entry| PluginLocalEntry {
            id: entry.id,
            display: entry.display,
            details: None,
            runtime: entry.runtime,
            versions: entry
                .versions
                .into_iter()
                .map(|version| PluginLocalVersion {
                    version: version.version,
                    file: version.file,
                    url: Some(version.url),
                    sha256: Some(version.sha256),
                    size: Some(version.size),
                })
                .collect(),
        })
        .collect();
    if let Ok(mut guard) = cache().lock() {
        *guard = Some(Cache {
            url,
            ca,
            at: Instant::now(),
            etag,
            entries: entries.clone(),
        });
    }
    Ok(entries)
}

/// 读取注册表上某个插件的 README；未指定版本时读取最新版本。
pub async fn readme(
    id: &str,
    version: Option<&str>,
) -> Result<String, VkxError> {
    let (url, ca) = settings();
    if url.is_empty() {
        return Err(VkxError::Invalid(
            "This deployment configures no plugin registry.".to_owned(),
        ));
    }
    let base = reqwest::Url::parse(&url)
        .map_err(|error| VkxError::Invalid(error.to_string()))?;
    let mut target = base;
    {
        let mut segments = target.path_segments_mut().map_err(|_| {
            VkxError::Invalid(format!("invalid registry URL: {url}"))
        })?;
        segments.clear();
        segments.extend(["api", "v1", "plugins", id, "readme"]);
    }
    if let Some(version) = version.filter(|version| !version.is_empty()) {
        target.query_pairs_mut().append_pair("version", version);
    }
    let client = build_client(&ca)?;
    let response = client
        .get(target)
        .header(reqwest::header::ACCEPT, "application/json")
        .header(reqwest::header::ACCEPT_ENCODING, "identity")
        .send()
        .await
        .map_err(|error| VkxError::Invalid(error.to_string()))?;
    let status = response.status();
    if !status.is_success() {
        return Err(VkxError::Invalid(format!(
            "The registry answered {} for the {id} README.",
            status.as_u16()
        )));
    }
    response
        .text()
        .await
        .map_err(|error| VkxError::Invalid(error.to_string()))
}

fn build_client(ca: &str) -> Result<reqwest::Client, VkxError> {
    let mut builder = reqwest::Client::builder()
        .timeout(Duration::from_secs(15));
    if !ca.is_empty() {
        let pem = std::fs::read_to_string(Path::new(ca))
            .map_err(|error| VkxError::Invalid(error.to_string()))?;
        let certificate = reqwest::Certificate::from_pem(pem.as_bytes())
            .map_err(|error| VkxError::Invalid(error.to_string()))?;
        builder = builder.add_root_certificate(certificate);
    }
    builder
        .build()
        .map_err(|error| VkxError::Invalid(error.to_string()))
}

impl Cache {
    fn snapshot(
        &self,
        url: &str,
        ca: &str,
    ) -> Option<(Instant, Option<String>, Vec<PluginLocalEntry>)> {
        (self.url == url && self.ca == ca).then(|| {
            (
                self.at,
                self.etag.clone(),
                self.entries.clone(),
            )
        })
    }
}

/// 合并本机与注册表目录：本机的展示与详情优先，注册表补充下载地址与校验信息，版本按
/// 新到旧合并，最终按 id 升序。
pub fn merge(
    local: Vec<PluginLocalEntry>,
    registry: Vec<PluginLocalEntry>,
) -> Vec<PluginLocalEntry> {
    let mut entries: std::collections::BTreeMap<String, PluginLocalEntry> =
        registry
            .into_iter()
            .map(|entry| (entry.id.clone(), entry))
            .collect();
    for entry in local {
        let id = entry.id.clone();
        match entries.remove(&id) {
            None => {
                entries.insert(id, entry);
            }
            Some(remote) => {
                let versions = merge_versions(entry.versions, remote.versions);
                entries.insert(
                    id,
                    PluginLocalEntry {
                        id: entry.id,
                        display: entry.display.or(remote.display),
                        details: entry.details.or(remote.details),
                        runtime: entry.runtime.or(remote.runtime),
                        versions,
                    },
                );
            }
        }
    }
    entries.into_values().collect()
}

fn merge_versions(
    local: Vec<PluginLocalVersion>,
    registry: Vec<PluginLocalVersion>,
) -> Vec<PluginLocalVersion> {
    let mut by_version: std::collections::BTreeMap<String, PluginLocalVersion> =
        std::collections::BTreeMap::new();
    for version in local {
        by_version.insert(version.version.clone(), version);
    }
    for version in registry {
        let merged = match by_version.remove(&version.version) {
            Some(mut existing) => {
                existing.file = version.file;
                existing.url = version.url;
                existing.sha256 = version.sha256;
                existing.size = version.size;
                existing
            }
            None => version,
        };
        by_version.insert(merged.version.clone(), merged);
    }
    let mut versions: Vec<PluginLocalVersion> = by_version.into_values().collect();
    versions.sort_by(|a, b| {
        crate::manifest::compare_versions(&b.version, &a.version)
    });
    versions
}
