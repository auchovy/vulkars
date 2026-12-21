// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 发布 bundle 的下载与前置校验（对应 TS `packages/server/src/handlers/plugin.ts` 的 `download`）。
//!
//! 下载前按目录公布的 `size` 与 512MB 上限约束读取量，边读边算 SHA-256；
//! 重定向不跟随，校验失败时临时目录自动清理。

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use futures_util::StreamExt;
use protocol::plugin::BundleSource;
use tokio::io::AsyncWriteExt;

use crate::VkxError;

/// 单次安装允许的最大 bundle 体积。
pub const MAX_BUNDLE_BYTES: u64 = 512 * 1024 * 1024;

static TEMP_SEQUENCE: AtomicU64 = AtomicU64::new(1);

/// 已落盘并通过校验的临时 bundle；离开作用域时删除临时目录。
pub struct StagedBundle {
    file: PathBuf,
    dir: PathBuf,
}

impl StagedBundle {
    pub fn file(&self) -> &Path {
        &self.file
    }
}

impl Drop for StagedBundle {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// 下载并校验一个已发布 bundle。
pub async fn download(source: &BundleSource) -> Result<StagedBundle, VkxError> {
    let url = reqwest::Url::parse(&source.url)
        .map_err(|error| VkxError::Invalid(error.to_string()))?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(VkxError::Invalid(format!(
            "A bundle must be downloaded over http or https: {}",
            source.url
        )));
    }
    let limit = source.size.unwrap_or(MAX_BUNDLE_BYTES);
    if limit > MAX_BUNDLE_BYTES {
        return Err(VkxError::Invalid(format!(
            "This bundle claims to be larger than {MAX_BUNDLE_BYTES} bytes."
        )));
    }

    let token = std::env::var("VULKARA_REGISTRY_TOKEN")
        .map(|value| value.trim().to_owned())
        .unwrap_or_default();
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(120))
        .build()
        .map_err(|error| VkxError::Invalid(error.to_string()))?;
    let mut request = client
        .get(url)
        .header(reqwest::header::ACCEPT, "application/json")
        .header(reqwest::header::ACCEPT_ENCODING, "identity");
    if !token.is_empty() {
        request = request.header(
            reqwest::header::AUTHORIZATION,
            format!("Bearer {token}"),
        );
    }
    let response = request
        .send()
        .await
        .map_err(|error| VkxError::Invalid(error.to_string()))?;
    if !response.status().is_success() {
        let status = response.status();
        return Err(VkxError::Invalid(format!(
            "Could not download the bundle: {} {} ({}).",
            status.as_u16(),
            status.canonical_reason().unwrap_or(""),
            source.url
        )));
    }

    let directory = unique_directory()?;
    let file = directory.join("bundle.vkx");
    let result = stage(response, &file, limit, source).await;
    match result {
        Ok(()) => Ok(StagedBundle {
            file,
            dir: directory,
        }),
        Err(error) => {
            let _ = std::fs::remove_dir_all(&directory);
            Err(error)
        }
    }
}

async fn stage(
    response: reqwest::Response,
    file: &Path,
    limit: u64,
    source: &BundleSource,
) -> Result<(), VkxError> {
    let mut output = tokio::fs::File::create(file)
        .await
        .map_err(|error| VkxError::Invalid(error.to_string()))?;
    let mut digest = archive::Sha256Digest::new();
    let mut total: u64 = 0;
    let mut stream = response.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|error| VkxError::Invalid(error.to_string()))?;
        total = total.saturating_add(chunk.len() as u64);
        if total > limit {
            return Err(VkxError::Invalid(format!(
                "The bundle is larger than the {limit} bytes its catalog published."
            )));
        }
        digest.update(&chunk);
        output
            .write_all(&chunk)
            .await
            .map_err(|error| VkxError::Invalid(error.to_string()))?;
    }
    output
        .flush()
        .await
        .map_err(|error| VkxError::Invalid(error.to_string()))?;
    drop(output);

    let actual = digest.finalize_hex();
    if let Some(expected) = &source.sha256 {
        if &actual != expected {
            return Err(VkxError::Invalid(format!(
                "The downloaded bundle is not the one its catalog published: {actual} instead of {expected}."
            )));
        }
    }
    if let Some(size) = source.size {
        if total != size {
            return Err(VkxError::Invalid(format!(
                "The downloaded bundle is {total} bytes, not the {size} its catalog published."
            )));
        }
    }
    Ok(())
}

fn unique_directory() -> Result<PathBuf, VkxError> {
    let base = std::env::temp_dir();
    for _ in 0..32 {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or_default();
        let sequence = TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let directory =
            base.join(format!("vulkara-bundle-{nanos:x}{sequence:x}"));
        match std::fs::create_dir(&directory) {
            Ok(()) => return Ok(directory),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                continue;
            }
            Err(error) => return Err(VkxError::Invalid(error.to_string())),
        }
    }
    Err(VkxError::Invalid(
        "Could not create a staging directory for the plugin bundle.".to_owned(),
    ))
}
