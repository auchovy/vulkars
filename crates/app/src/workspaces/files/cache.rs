// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 文件内容缓存记账（`content-cache.ts`）。

use std::collections::HashSet;

use super::node::{FileContent, FileEncoding};

/// 文件内容缓存最大条目数。
pub const MAX_FILE_CONTENT_ENTRIES: usize = 40;

/// 文件内容缓存最大字节预算（20 MiB）。
pub const MAX_FILE_CONTENT_BYTES: usize = 20 * 1024 * 1024;

/// 估算一份文件内容占用的字节数（与 TS `approxBytes` 保持一致）。
pub fn approx_bytes(content: &FileContent) -> usize {
    let body = content.bytes_len.unwrap_or_else(|| {
        let units = content.content.encode_utf16().count();
        units
            * if content.encoding == FileEncoding::Base64 {
                1
            } else {
                2
            }
    });
    body + (content.diff_chars + content.patch_chars) * 2
}

/// 按最近使用顺序记录的字节预算。每个文件提供者各持有一份，互不影响。
#[derive(Clone, Debug, Default)]
pub struct FileContentCache {
    entries: Vec<(String, usize)>,
    total: usize,
}

impl FileContentCache {
    pub fn new() -> Self {
        Self::default()
    }

    /// 触碰条目（可同时更新字节数）；不存在且未给字节数时忽略。
    pub fn touch(&mut self, path: &str, bytes: Option<usize>) {
        let previous = self
            .entries
            .iter()
            .find(|(key, _)| key == path)
            .map(|(_, v)| *v);
        if previous.is_none() && bytes.is_none() {
            return;
        }
        let next = bytes.or(previous).unwrap_or(0);
        self.entries.retain(|(key, _)| key != path);
        self.entries.push((path.to_string(), next));
        self.total = self.total + next - previous.unwrap_or(0);
    }

    pub fn remove(&mut self, path: &str) {
        if let Some(index) = self.entries.iter().position(|(key, _)| key == path) {
            let (_, bytes) = self.entries.remove(index);
            self.total -= bytes;
        }
    }

    pub fn reset(&mut self) {
        self.entries.clear();
        self.total = 0;
    }

    /// 丢弃最旧条目直到满足数量与字节上限，`keep` 中的路径受保护并轮转到最新端。
    /// 只遍历一轮，受保护条目本身超预算时也不会死循环。
    pub fn evict(&mut self, keep: Option<&HashSet<String>>) -> Vec<String> {
        let mut evicted = Vec::new();
        let mut remaining = self.entries.len();
        while remaining > 0
            && (self.entries.len() > MAX_FILE_CONTENT_ENTRIES
                || self.total > MAX_FILE_CONTENT_BYTES)
        {
            remaining -= 1;
            let Some((path, _)) = self.entries.first().cloned() else {
                break;
            };
            if keep.is_some_and(|keep| keep.contains(&path)) {
                self.touch(&path, None);
                continue;
            }
            self.remove(&path);
            evicted.push(path);
        }
        evicted
    }

    pub fn total_bytes(&self) -> usize {
        self.total
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn contains(&self, path: &str) -> bool {
        self.entries.iter().any(|(key, _)| key == path)
    }
}
