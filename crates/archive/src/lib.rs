// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 公用归档与摘要能力：确定性 gzip tar 打包、读取、安全解包与 SHA-256 校验。
//!
//! 本 crate 不依赖业务领域类型，供插件包（`.vkx`）及其他归档场景共用。
//! 打包结果可复现：条目按路径升序写入，使用 ustar 头，mtime 归零、权限固定为 0644。

use std::collections::BTreeMap;
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};

use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use sha2::{Digest, Sha256};

/// 归档条目：相对于归档根的POSIX路径 + 文件字节。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub path: String,
    pub bytes: Vec<u8>,
}

/// 归档读写错误。
#[derive(Debug, thiserror::Error)]
pub enum ArchiveError {
    #[error("invalid archive entry path: {0}")]
    InvalidPath(String),
    #[error("duplicate archive entry: {0}")]
    DuplicateEntry(String),
    #[error("archive contains unsupported entry type for {0}")]
    UnsupportedEntry(String),
    #[error("archive entry is not valid UTF-8")]
    NonUtf8Path,
    #[error("invalid archive: {0}")]
    Io(#[from] std::io::Error),
}

/// 流式 SHA-256 摘要器，供下载边校验边落盘等场景使用。
pub struct Sha256Digest {
    inner: Sha256,
}

impl Sha256Digest {
    /// 创建新的摘要器。
    pub fn new() -> Self {
        Self {
            inner: Sha256::new(),
        }
    }

    /// 追加一段字节。
    pub fn update(&mut self, bytes: &[u8]) {
        self.inner.update(bytes);
    }

    /// 结束摘要并返回小写十六进制字符串。
    pub fn finalize_hex(self) -> String {
        hex::encode(self.inner.finalize())
    }
}

impl Default for Sha256Digest {
    fn default() -> Self {
        Self::new()
    }
}

/// 计算字节内容的 SHA-256，返回小写十六进制字符串。
pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256Digest::new();
    hasher.update(bytes);
    hasher.finalize_hex()
}

/// 将一组条目打包为确定性 gzip tar（`.vkx` 格式兼容）。
///
/// 条目按路径字节序排序；mtime 归零、uid/gid 为 0、权限 0644。
pub fn pack(mut entries: Vec<Entry>) -> Result<Vec<u8>, ArchiveError> {
    let mut by_path = BTreeMap::new();
    for entry in entries.drain(..) {
        let path = normalize_path(&entry.path)?;
        if by_path.insert(path.clone(), entry.bytes).is_some() {
            return Err(ArchiveError::DuplicateEntry(path));
        }
    }

    let mut tar = tar::Builder::new(Vec::new());
    for (path, bytes) in by_path {
        let mut header = tar::Header::new_ustar();
        header.set_entry_type(tar::EntryType::Regular);
        header.set_size(bytes.len() as u64);
        header.set_mode(0o644);
        header.set_uid(0);
        header.set_gid(0);
        header.set_mtime(0);
        tar.append_data(&mut header, &path, bytes.as_slice())?;
    }
    tar.finish()?;
    let raw = tar.into_inner()?;

    let mut encoder = GzEncoder::new(Vec::new(), Compression::best());
    encoder.write_all(&raw)?;
    Ok(encoder.finish()?)
}

/// 读取 gzip tar 中的全部普通文件条目，按路径升序返回。
pub fn read(bytes: &[u8]) -> Result<Vec<Entry>, ArchiveError> {
    let mut archive = tar::Archive::new(GzDecoder::new(Cursor::new(bytes)));
    let mut entries = Vec::new();
    let mut seen = BTreeMap::new();

    for item in archive.entries()? {
        let mut item = item?;
        let path = entry_path(&item)?;
        let entry_type = item.header().entry_type();
        if !(entry_type.is_file() || entry_type == tar::EntryType::Regular) {
            return Err(ArchiveError::UnsupportedEntry(path));
        }
        if seen.insert(path.clone(), ()).is_some() {
            return Err(ArchiveError::DuplicateEntry(path));
        }
        let mut content = Vec::new();
        item.read_to_end(&mut content)?;
        entries.push(Entry {
            path,
            bytes: content,
        });
    }

    entries.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(entries)
}

/// 将 gzip tar 安全解包到目标目录。
///
/// 只允许普通文件；拒绝绝对路径、`..`、符号链接等任何可能越出根目录的条目。
pub fn extract(bytes: &[u8], root: &Path) -> Result<Vec<String>, ArchiveError> {
    extract_entries(&read(bytes)?, root)
}

/// 将已经读取并校验过的条目安全写入目标目录，避免重复解压归档。
pub fn extract_entries(entries: &[Entry], root: &Path) -> Result<Vec<String>, ArchiveError> {
    let mut written = Vec::new();
    for entry in entries {
        let relative = safe_relative(&entry.path)?;
        let target = root.join(&relative);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&target, &entry.bytes)?;
        written.push(entry.path.clone());
    }
    Ok(written)
}

fn entry_path<R: Read>(item: &tar::Entry<'_, R>) -> Result<String, ArchiveError> {
    let path = item.path()?;
    let text = path.to_str().ok_or(ArchiveError::NonUtf8Path)?.to_string();
    normalize_path(&text)
}

/// 校验并规范化归档内路径，仅接受以 `/` 分隔的相对路径。
pub fn normalize_path(path: &str) -> Result<String, ArchiveError> {
    if path.is_empty() || path.starts_with('/') || path.starts_with("./") || path.contains('\\') {
        return Err(ArchiveError::InvalidPath(path.to_string()));
    }
    let mut parts = Vec::new();
    for part in path.split('/') {
        if part.is_empty() || part == "." || part == ".." {
            return Err(ArchiveError::InvalidPath(path.to_string()));
        }
        parts.push(part);
    }
    Ok(parts.join("/"))
}

fn safe_relative(path: &str) -> Result<PathBuf, ArchiveError> {
    let normalized = normalize_path(path)?;
    let mut out = PathBuf::new();
    for part in normalized.split('/') {
        out.push(part);
    }
    Ok(out)
}
