// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 持久化目标的键规范与草稿存储契约（对应
//! `packages/app/src/runtime/persistence/storage.ts`、`drafts.ts` 与
//! `packages/app/src/runtime/server/scope.ts`）。
//!
//! 这里只负责算出“写到哪个存储、哪个键”以及校验 `\0` 作用域键；
//! 真正的读写引擎由后续 `store` crate 提供。当前提供
//! [`MemoryDraftStore`] 作为尚未接线时的占位实现。

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};

/// 全局持久化存储名（`localStorage` 前缀）。
pub const GLOBAL_STORAGE: &str = "vulkara.global.dat";

/// 窗口级持久化存储名前缀。
pub const WINDOW_STORAGE: &str = "vulkara.window";

/// 应用自有本地存储键的前缀。
pub const LOCAL_PREFIX: &str = "vulkara.";

/// 设置存储键。
pub const SETTINGS_KEY: &str = "settings.v3";

/// 界面语言存储键。
pub const LANGUAGE_KEY: &str = "language";

/// 布局存储键。
pub const LAYOUT_KEY: &str = "layout";

/// 旧版布局存储键（仅作为迁移来源）。
pub const LAYOUT_KEY_V6: &str = "layout.v6";

/// 模型选择存储键。
pub const MODEL_KEY: &str = "model";

/// 服务器列表存储键。
pub const SERVER_KEY: &str = "server";

/// 旧版服务器列表存储键（仅作为迁移来源）。
pub const SERVER_KEY_V3: &str = "server.v3";

/// 首页服务器折叠状态存储键。
pub const HOME_SERVERS_KEY: &str = "home.servers";

/// 首页置顶会话存储键。
pub const HOME_PINNED_SESSIONS_KEY: &str = "home.pinned-sessions";

/// 收件箱已解决项存储键。
pub const INBOX_RESOLVED_KEY: &str = "inbox.resolved";

/// 收件箱已读状态存储键。
pub const INBOX_SEEN_KEY: &str = "inbox.seen";

/// 侧栏会话顺序存储键。
pub const REPLICA_SIDEBAR_SESSIONS_KEY: &str = "replica.sidebar.sessions";

/// 命令目录存储键。
pub const COMMAND_CATALOG_KEY: &str = "command.catalog.v1";

/// 插件服务器列表存储键。
pub const PLUGIN_SERVERS_KEY: &str = "plugin.servers";

/// 每个草稿保存的键，对应 `DRAFT_PERSISTED_KEYS`。
pub const DRAFT_PERSISTED_KEYS: [&str; 4] =
    ["prompt", "comments", "file-view", "layout"];

/// 作用域片段里出现非法字符时的错误。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScopeError {
    /// 某个片段包含 NUL 字节，拼接后会产生歧义。
    NullByte { label: &'static str },
}

impl fmt::Display for ScopeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NullByte { label } => write!(f, "{label}不能包含空字节"),
        }
    }
}

impl std::error::Error for ScopeError {}

/// 服务器作用域（对应 TS `ServerScope`）。
///
/// 本地服务器的键是 `local`；远程服务器使用连接键本身。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ServerScope(String);

impl ServerScope {
    /// 本地服务器的作用域，对应 TS `ServerScope.local`。
    pub fn local() -> Self {
        Self("local".to_owned())
    }

    /// 校验并包装一个已有作用域字符串。
    pub fn new(value: &str) -> Result<Self, ScopeError> {
        if value.contains('\0') {
            return Err(ScopeError::NullByte {
                label: "服务器作用域",
            });
        }
        Ok(Self(value.to_owned()))
    }

    /// 由服务器连接键推导作用域，对应 TS `ServerScope.fromServerKey`。
    ///
    /// 桌面内置 sidecar 与指定的规范本地服务器都归入 `local`。
    pub fn from_server_key(
        key: &str,
        canonical_local: Option<&str>,
    ) -> Result<Self, ScopeError> {
        if key == "sidecar" || canonical_local == Some(key) {
            return Ok(Self::local());
        }
        Self::new(key)
    }

    /// 作用域字符串。
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// 是否为本地作用域。
    pub fn is_local(&self) -> bool {
        self.0 == "local"
    }
}

impl fmt::Display for ServerScope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// 带服务器作用域的持久化键（对应 TS `ScopedKey`）。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ScopedKey(String);

impl ScopedKey {
    /// 把作用域与若干键片段用 `\0` 连接，对应 TS `ScopedKey.from`。
    pub fn from(
        scope: &ServerScope,
        parts: &[&str],
    ) -> Result<Self, ScopeError> {
        let mut out = String::from(scope.as_str());
        for part in parts {
            if part.contains('\0') {
                return Err(ScopeError::NullByte {
                    label: "作用域键片段",
                });
            }
            out.push('\0');
            out.push_str(part);
        }
        Ok(Self(out))
    }

    /// 带尾部分隔符的键前缀，对应 TS `ScopedKey.prefix`。
    pub fn prefix(
        scope: &ServerScope,
        parts: &[&str],
    ) -> Result<String, ScopeError> {
        let mut out = Self::from(scope, parts)?.0;
        out.push('\0');
        Ok(out)
    }

    /// 拼接后的键字符串。
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// 取出拥有的键字符串。
    pub fn into_string(self) -> String {
        self.0
    }
}

/// 一个持久化目标的描述（对应 TS `PersistTarget`）。
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct PersistTarget {
    /// 存储内使用的键。
    pub key: String,
    /// 存储名；`None` 表示默认存储（由窗口解析或调用方选择）。
    pub storage: Option<String>,
    /// 是否按窗口隔离，写出前需经 [`resolve_window_target`]。
    pub window: bool,
    /// 是否写入草稿存储（对应 TS 的 `draft: true`）。
    pub draft: bool,
    /// 旧版工作区存储名别名，读取和删除时一并处理。
    pub workspace_storage_aliases: Vec<String>,
}

/// 解析窗口作用域目标时的错误。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PersistError {
    /// 窗口作用域目标缺少窗口 ID。
    MissingWindowId,
}

impl fmt::Display for PersistError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingWindowId => {
                f.write_str("窗口作用域存储需要窗口 ID")
            }
        }
    }
}

impl std::error::Error for PersistError {}

/// 持久化目标构造器（对应 TS `Persist`）。
pub struct Persist;

impl Persist {
    /// 全局存储中的键。
    pub fn global(key: &str) -> PersistTarget {
        PersistTarget {
            key: key.to_owned(),
            storage: Some(GLOBAL_STORAGE.to_owned()),
            ..PersistTarget::default()
        }
    }

    /// 当前窗口独立存储中的键；写出前需调用 [`resolve_window_target`]。
    pub fn window(key: &str) -> PersistTarget {
        PersistTarget {
            key: key.to_owned(),
            window: true,
            ..PersistTarget::default()
        }
    }

    /// 某个草稿独立存储中的键，键名带 `draft:` 前缀。
    pub fn draft(draft_id: &str, key: &str) -> PersistTarget {
        PersistTarget {
            key: format!("draft:{key}"),
            storage: Some(draft_storage(draft_id)),
            ..PersistTarget::default()
        }
    }

    /// 带服务器作用域的全局键。
    pub fn server_global(
        scope: &ServerScope,
        key: &str,
    ) -> Result<PersistTarget, ScopeError> {
        if scope.is_local() {
            return Ok(Self::global(key));
        }
        let scoped = ScopedKey::from(scope, &[key])?;
        Ok(PersistTarget {
            key: scoped.into_string(),
            storage: Some(GLOBAL_STORAGE.to_owned()),
            ..PersistTarget::default()
        })
    }

    /// 本地工作区存储中的键。
    pub fn workspace(dir: &str, key: &str) -> PersistTarget {
        local_workspace_target(dir, format!("workspace:{key}"))
    }

    /// 带服务器作用域的工作区键。
    pub fn server_workspace(
        scope: &ServerScope,
        dir: &str,
        key: &str,
    ) -> Result<PersistTarget, ScopeError> {
        server_workspace_target(scope, dir, format!("workspace:{key}"))
    }

    /// 本地工作区中某个会话的键。
    pub fn session(
        dir: &str,
        session_id: &str,
        key: &str,
    ) -> PersistTarget {
        local_workspace_target(
            dir,
            format!("session:{session_id}:{key}"),
        )
    }

    /// 带服务器作用域的会话键。
    pub fn server_session(
        scope: &ServerScope,
        dir: &str,
        session_id: &str,
        key: &str,
    ) -> Result<PersistTarget, ScopeError> {
        server_workspace_target(
            scope,
            dir,
            format!("session:{session_id}:{key}"),
        )
    }

    /// 有会话时用会话键，否则用工作区键。
    pub fn scoped(
        dir: &str,
        session_id: Option<&str>,
        key: &str,
    ) -> PersistTarget {
        match session_id {
            Some(session_id) => Self::session(dir, session_id, key),
            None => Self::workspace(dir, key),
        }
    }

    /// 带服务器作用域版本选择：[`Persist::scoped`]。
    pub fn server_scoped(
        scope: &ServerScope,
        dir: &str,
        session_id: Option<&str>,
        key: &str,
    ) -> Result<PersistTarget, ScopeError> {
        match session_id {
            Some(session_id) => {
                Self::server_session(scope, dir, session_id, key)
            }
            None => Self::server_workspace(scope, dir, key),
        }
    }

    /// 把目标标记为草稿存储，对应 TS `Persist.prompt`。
    pub fn prompt(target: PersistTarget) -> PersistTarget {
        PersistTarget { draft: true, ..target }
    }
}

fn local_workspace_target(dir: &str, key: String) -> PersistTarget {
    let normalized = path_key(dir);
    PersistTarget {
        key,
        storage: Some(workspace_storage(&normalized)),
        workspace_storage_aliases: workspace_storage_aliases(dir),
        ..PersistTarget::default()
    }
}

fn server_workspace_target(
    scope: &ServerScope,
    dir: &str,
    key: String,
) -> Result<PersistTarget, ScopeError> {
    if !scope.is_local() {
        let normalized = path_key(dir);
        let scoped = ScopedKey::from(scope, &[normalized.as_str()])?;
        return Ok(PersistTarget {
            key,
            storage: Some(workspace_storage(scoped.as_str())),
            ..PersistTarget::default()
        });
    }
    Ok(local_workspace_target(dir, key))
}

/// 解析窗口作用域目标，补上当前窗口的存储名（对应 TS `resolveTarget`）。
///
/// 非窗口目标原样返回；窗口 ID 为空时返回错误，避免多个窗口
/// 写入同一份存储。
pub fn resolve_window_target(
    target: PersistTarget,
    window_id: &str,
) -> Result<PersistTarget, PersistError> {
    if !target.window {
        return Ok(target);
    }
    if window_id.is_empty() {
        return Err(PersistError::MissingWindowId);
    }
    Ok(PersistTarget {
        storage: Some(window_storage(window_id)),
        ..target
    })
}

/// 草稿存储或全局存储里实际落盘键的拼接方式（对应 TS
/// `${storage ?? "default"}:${key}`）。
pub fn storage_entry_key(storage: Option<&str>, key: &str) -> String {
    format!("{}:{key}", storage.unwrap_or("default"))
}

/// FNV-1a 32 位校验和，按 UTF-16 码元计算后转成 36 进制。
///
/// 复用 TS `checksum` 的算法，保证与旧客户端的存储名一致；
/// 空串返回 `None`（对应 TS 的 `undefined`）。
pub fn checksum(content: &str) -> Option<String> {
    if content.is_empty() {
        return None;
    }
    let mut hash: u32 = 0x811c_9dc5;
    for unit in content.encode_utf16() {
        hash ^= u32::from(unit);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    Some(to_base36(hash))
}

fn to_base36(mut value: u32) -> String {
    if value == 0 {
        return "0".to_owned();
    }
    const DIGITS: &[u8; 36] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let mut digits = Vec::new();
    while value > 0 {
        let index = (value % 36) as usize;
        digits.push(char::from(DIGITS[index]));
        value /= 36;
    }
    digits.iter().rev().collect()
}

/// 工作区存储名：安全前缀 + 规范化路径校验和。
pub fn workspace_storage(dir: &str) -> String {
    let head = storage_head(dir, "workspace");
    let sum = checksum(dir).unwrap_or_else(|| "0".to_owned());
    format!("vulkara.workspace.{head}.{sum}.dat")
}

/// 草稿存储名：安全前缀 + 草稿 ID 校验和。
pub fn draft_storage(draft_id: &str) -> String {
    let head = storage_head(draft_id, "draft");
    let sum = checksum(draft_id).unwrap_or_else(|| "0".to_owned());
    format!("vulkara.draft.{head}.{sum}.dat")
}

/// 窗口存储名；窗口 ID 为空时使用 `browser`。
pub fn window_storage(window_id: &str) -> String {
    let source = if window_id.is_empty() {
        "browser"
    } else {
        window_id
    };
    let safe: String = source
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-') {
                ch
            } else {
                '-'
            }
        })
        .collect();
    format!("{WINDOW_STORAGE}.{safe}.dat")
}

/// 工作区存储的旧名别名，用于搬迁旧客户端留下的值。
pub fn workspace_storage_aliases(dir: &str) -> Vec<String> {
    let key = path_key(dir);
    let storage = workspace_storage(&key);
    let mut result = Vec::new();
    let raw = workspace_storage(dir);
    if raw != storage {
        result.push(raw);
    }
    let drive = key.len() >= 3
        && key.as_bytes()[1] == b':'
        && key.as_bytes()[2] == b'/';
    if drive {
        let backslash = workspace_storage(&key.replace('/', "\\"));
        if backslash != storage && !result.contains(&backslash) {
            result.push(backslash);
        }
    }
    result
}

fn storage_head(value: &str, fallback: &str) -> String {
    // TS 用 UTF-16 码元截取前 12 个字符，再替换成安全文件名字符。
    let mut head = String::new();
    for unit in value.encode_utf16().take(12) {
        let safe = char::from_u32(u32::from(unit))
            .filter(|ch| {
                ch.is_ascii_alphanumeric()
                    || matches!(ch, '.' | '_' | '-')
            })
            .unwrap_or('-');
        head.push(safe);
    }
    if head.is_empty() {
        return fallback.to_owned();
    }
    head
}

/// 可比较的目录路径（对应 `@vulkara/util/path` 的 `comparablePath`）。
///
/// Windows 路径统一成正斜杠，根目录以外去掉尾部斜杠。
pub fn path_key(path: &str) -> String {
    let value = if is_windows_path(path) {
        path.replace('\\', "/")
    } else {
        path.to_owned()
    };
    let trimmed = value.trim_end_matches('/');
    if trimmed.is_empty() && value.starts_with('/') {
        return "/".to_owned();
    }
    if is_drive(trimmed) {
        return format!("{trimmed}/");
    }
    trimmed.to_owned()
}

fn is_drive(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() == 2
        && bytes[1] == b':'
        && bytes[0].is_ascii_alphabetic()
}

fn is_windows_path(value: &str) -> bool {
    value.as_bytes().get(1) == Some(&b':') || value.starts_with("\\\\")
}

/// 草稿里引用的媒体文件（对应 TS `BlobReference`）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlobReference {
    /// 附件 id。
    pub id: String,
    /// 可供界面预览的地址。
    pub url: String,
}

/// 草稿存储读写失败的原因。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StoreError {
    /// 底层持久化尚未接线，或发生 I/O 错误。
    Unavailable(String),
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unavailable(message) => {
                write!(f, "草稿存储不可用：{message}")
            }
        }
    }
}

impl std::error::Error for StoreError {}

/// 草稿文档与媒体存储契约（对应 TS `DraftStore`）。
///
/// 后续由 `store` crate 提供真实实现；当前
/// [`MemoryDraftStore`] 用于接线与测试。
pub trait DraftStore {
    /// 读取某个键的文档原文。
    fn get_item(&self, key: &str) -> Result<Option<String>, StoreError>;
    /// 写入某个键的文档原文。
    fn set_item(
        &mut self,
        key: &str,
        value: String,
    ) -> Result<(), StoreError>;
    /// 删除某个键的文档。
    fn remove_item(&mut self, key: &str) -> Result<(), StoreError>;
    /// 保存图片等二进制附件，返回引用。
    fn put_blob(&mut self, bytes: &[u8])
        -> Result<BlobReference, StoreError>;
    /// 保存已编码的文档，对应 TS `setDocument`。
    fn set_document(
        &mut self,
        key: &str,
        document: serde_json::Value,
    ) -> Result<(), StoreError>;
}

/// 内存里的 [`DraftStore`]，用于占位、测试与尚未接线时的默认实现。
#[derive(Default)]
pub struct MemoryDraftStore {
    items: BTreeMap<String, String>,
    blobs: BTreeMap<String, Vec<u8>>,
}

impl MemoryDraftStore {
    /// 创建一个空的草稿存储。
    pub fn new() -> Self {
        Self::default()
    }

    /// 读取已保存的二进制附件。
    pub fn blob(&self, id: &str) -> Option<&[u8]> {
        self.blobs.get(id).map(Vec::as_slice)
    }
}

impl DraftStore for MemoryDraftStore {
    fn get_item(&self, key: &str) -> Result<Option<String>, StoreError> {
        Ok(self.items.get(key).cloned())
    }

    fn set_item(
        &mut self,
        key: &str,
        value: String,
    ) -> Result<(), StoreError> {
        self.items.insert(key.to_owned(), value);
        Ok(())
    }

    fn remove_item(&mut self, key: &str) -> Result<(), StoreError> {
        self.items.remove(key);
        Ok(())
    }

    fn put_blob(
        &mut self,
        bytes: &[u8],
    ) -> Result<BlobReference, StoreError> {
        let id = format!("blob-{}", blob_digest(bytes));
        self.blobs.insert(id.clone(), bytes.to_vec());
        let url = format!("memory://blob/{id}");
        Ok(BlobReference { id, url })
    }

    fn set_document(
        &mut self,
        key: &str,
        document: serde_json::Value,
    ) -> Result<(), StoreError> {
        let encoded = serde_json::to_string(&document)
            .map_err(|error| StoreError::Unavailable(error.to_string()))?;
        self.items.insert(key.to_owned(), encoded);
        Ok(())
    }
}

fn blob_digest(bytes: &[u8]) -> String {
    let mut hash: u32 = 0x811c_9dc5;
    for byte in bytes {
        hash ^= u32::from(*byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    format!("{hash:08x}{}", bytes.len())
}
