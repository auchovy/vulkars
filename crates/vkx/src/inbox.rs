// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 插件投递到应用 inbox 的消息存储（对应 TS `packages/core/src/plugin/inbox.ts`）。
//!
//! 每条消息在 KV 中占三个键：消息本体、`externalID` 索引（重复发布即更新）与
//! owner 索引（用户按 id 标记已读或删除时不用知道发布插件）。键里的字符串按
//! UTF-16 码元定宽十六进制转义，保证前缀与分隔符无歧义。

use std::fmt::Write as _;
use std::time::{SystemTime, UNIX_EPOCH};

use protocol::id::PluginId;
use protocol::plugin::{InboxMessage, InboxRecord, InboxStatus};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::VkxError;

const NAMESPACE: &str = "plugin-inbox:";
const MESSAGES: &str = "plugin-inbox:msg:";

/// inbox 需要的最小 KV 接口；由内核存储适配实现。
pub trait KvStore {
    fn get(&self, key: &str) -> Result<Option<String>, VkxError>;
    fn set(&self, key: &str, value: &str) -> Result<(), VkxError>;
    fn delete(&self, key: &str) -> Result<bool, VkxError>;
    fn scan(&self, prefix: &str) -> Result<Vec<(String, String)>, VkxError>;
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Stored {
    id: String,
    plugin: String,
    #[serde(rename = "externalID")]
    external_id: String,
    title: String,
    summary: String,
    status: InboxStatus,
    #[serde(rename = "createdAt")]
    created_at: i64,
    #[serde(rename = "expiresAt", default, skip_serializing_if = "Option::is_none")]
    expires_at: Option<i64>,
    #[serde(
        default,
        deserialize_with = "optional_payload",
        skip_serializing_if = "Option::is_none"
    )]
    payload: Option<serde_json::Value>,
    seen: bool,
    #[serde(rename = "updatedAt")]
    updated_at: i64,
}

/// 缺省反序列化为 `None`，显式 `null` 保留为 `Some(Value::Null)`，与 TS 区分
/// `undefined` 和 JSON `null` 的存储语义一致。
fn optional_payload<'de, D>(deserializer: D) -> Result<Option<serde_json::Value>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    serde_json::Value::deserialize(deserializer).map(Some)
}

fn now_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or_default()
}

fn escape(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len() * 4);
    for unit in value.encode_utf16() {
        let _ = write!(escaped, "{unit:04x}");
    }
    escaped
}

fn message_key(plugin: &str, id: &str) -> String {
    format!("{MESSAGES}{}:{id}", escape(plugin))
}

fn external_key(plugin: &str, external_id: &str) -> String {
    format!(
        "{NAMESPACE}ext:{}:{}",
        escape(plugin),
        escape(external_id)
    )
}

fn owner_key(id: &str) -> String {
    format!("{NAMESPACE}own:{id}")
}

fn read(kv: &dyn KvStore, key: &str) -> Result<Option<Stored>, VkxError> {
    let Some(raw) = kv.get(key)? else {
        return Ok(None);
    };
    Ok(serde_json::from_str::<Stored>(&raw).ok())
}

fn write(kv: &dyn KvStore, key: &str, record: &Stored) -> Result<(), VkxError> {
    let raw = serde_json::to_string(record)
        .map_err(|error| VkxError::Storage(error.to_string()))?;
    kv.set(key, &raw)
}

fn scan(kv: &dyn KvStore, prefix: &str) -> Result<Vec<Stored>, VkxError> {
    Ok(kv
        .scan(prefix)?
        .into_iter()
        .filter_map(|(_, value)| serde_json::from_str::<Stored>(&value).ok())
        .collect())
}

fn to_record(stored: Stored) -> InboxRecord {
    InboxRecord {
        id: stored.id,
        plugin: PluginId::new(stored.plugin),
        external_id: stored.external_id,
        title: stored.title,
        summary: stored.summary,
        status: stored.status,
        created_at: stored.created_at,
        expires_at: stored.expires_at,
        payload: stored.payload,
        seen: stored.seen,
        updated_at: stored.updated_at,
    }
}

/// 列出全部插件发布的消息，按创建时间新到旧。
pub fn list(kv: &dyn KvStore) -> Result<Vec<InboxRecord>, VkxError> {
    let mut records = scan(kv, MESSAGES)?;
    records.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    Ok(records.into_iter().map(to_record).collect())
}

/// 安装时清理旧目录后，用户按 id 删除一条消息（无论属于哪个插件）。
pub fn remove(kv: &dyn KvStore, id: &str) -> Result<(), VkxError> {
    let Some(plugin) = kv.get(&owner_key(id))? else {
        return Ok(());
    };
    remove_message(kv, &plugin, id)
}

/// 用户按 id 标记一条消息已读，并通知发布者（当前无运行期插件监听者）。
pub fn mark(kv: &dyn KvStore, id: &str) -> Result<(), VkxError> {
    let Some(plugin) = kv.get(&owner_key(id))? else {
        return Ok(());
    };
    let key = message_key(&plugin, id);
    let Some(previous) = read(kv, &key)? else {
        return Ok(());
    };
    if previous.plugin != plugin || previous.seen {
        return Ok(());
    }
    let next = Stored {
        seen: true,
        updated_at: now_millis(),
        ..previous
    };
    write(kv, &key, &next)
}

fn remove_message(kv: &dyn KvStore, plugin: &str, id: &str) -> Result<(), VkxError> {
    let key = message_key(plugin, id);
    let Some(previous) = read(kv, &key)? else {
        return Ok(());
    };
    if previous.plugin != plugin {
        return Ok(());
    }
    kv.delete(&key)?;
    kv.delete(&external_key(plugin, &previous.external_id))?;
    kv.delete(&owner_key(id))?;
    Ok(())
}

/// 以指定插件身份发布或更新一条消息；同一 `externalID` 复用记录 id 并保留状态与已读标记。
pub fn publish(
    kv: &dyn KvStore,
    plugin: &str,
    message: &InboxMessage,
) -> Result<String, VkxError> {
    let now = now_millis();
    let known = kv.get(&external_key(plugin, &message.external_id))?;
    let id = known
        .clone()
        .unwrap_or_else(|| Uuid::new_v4().to_string());
    let previous = match known {
        Some(_) => read(kv, &message_key(plugin, &id))?,
        None => None,
    };
    let existing = previous.filter(|record| record.plugin == plugin);
    let status = existing
        .as_ref()
        .map(|record| record.status)
        .or(message.status)
        .unwrap_or(InboxStatus::Pending);
    let created_at = existing
        .as_ref()
        .map(|record| record.created_at)
        .or(message.created_at)
        .unwrap_or(now);
    let seen = existing.as_ref().map(|record| record.seen).unwrap_or(false);
    let expires_at = message.expires_at.or_else(|| {
        existing.as_ref().and_then(|record| record.expires_at)
    });
    let payload = message.payload.clone().or_else(|| {
        existing.as_ref().and_then(|record| record.payload.clone())
    });
    let record = Stored {
        id: id.clone(),
        plugin: plugin.to_owned(),
        external_id: message.external_id.clone(),
        title: message.title.clone(),
        summary: message.summary.clone(),
        status,
        created_at,
        expires_at,
        payload,
        seen,
        updated_at: now,
    };
    write(kv, &message_key(plugin, &id), &record)?;
    if existing.is_none() {
        kv.set(&external_key(plugin, &message.external_id), &id)?;
        kv.set(&owner_key(&id), plugin)?;
    }
    Ok(id)
}

/// 某个插件视角的消息列表，保持 KV 键顺序（TS 侧同样不按时间排序）。
pub fn list_for(kv: &dyn KvStore, plugin: &str) -> Result<Vec<InboxRecord>, VkxError> {
    let prefix = format!("{MESSAGES}{}:", escape(plugin));
    let records = scan(kv, &prefix)?
        .into_iter()
        .filter(|record| record.plugin == plugin);
    Ok(records.map(to_record).collect())
}

/// 插件删除自己的消息。
pub fn remove_for(kv: &dyn KvStore, plugin: &str, id: &str) -> Result<(), VkxError> {
    remove_message(kv, plugin, id)
}

/// 插件把自己的消息标记为已读（不触发用户已读通知）。
pub fn mark_seen(kv: &dyn KvStore, plugin: &str, id: &str) -> Result<(), VkxError> {
    let key = message_key(plugin, id);
    let Some(previous) = read(kv, &key)? else {
        return Ok(());
    };
    if previous.plugin != plugin || previous.seen {
        return Ok(());
    }
    let next = Stored {
        seen: true,
        updated_at: now_millis(),
        ..previous
    };
    write(kv, &key, &next)
}
