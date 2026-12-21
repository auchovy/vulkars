// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::id::{PermissionId, SessionId};

/// 等待用户决定的权限请求。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PermissionRequest {
    pub id: PermissionId,
    #[serde(rename = "sessionID")]
    pub session_id: SessionId,
    /// 被审批的动作，例如工具名。
    pub action: String,
    /// 动作涉及的资源描述。
    pub resources: Vec<String>,
    /// 用户选择 `always` 时要持久化为允许规则的资源。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub save: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Value>,
    /// 发起请求的来源；直接由 API 创建的请求可以为空。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<PermissionSource>,
    /// 评估规则给出的说明（例如无人值守时的拒绝原因）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

/// 用户对权限请求的答复；`reject` 会以工具错误回填给模型。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PermissionReply {
    Once,
    Always,
    Reject,
}

/// `POST /api/session/:session_id/permission/:request_id/reply` 的请求体。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PermissionReplyRequest {
    pub decision: PermissionReply,
    /// 拒绝时附加给模型的反馈文本。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

/// `POST /api/session/:session_id/permission` 的请求体。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PermissionAskRequest {
    /// 调用方指定的请求 id；缺省时由内核生成。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<PermissionId>,
    pub action: String,
    pub resources: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub save: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<PermissionSource>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
}

/// 权限评估与创建请求的结果；仅 `ask` 会留下挂起请求。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PermissionAskResponse {
    pub id: PermissionId,
    pub effect: PermissionEffect,
}

/// 已保存允许规则的创建与更新时间（Unix 毫秒时间戳）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PermissionSavedTime {
    pub created: i64,
    pub updated: i64,
}

/// 已保存的“始终允许”权限记录。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PermissionSavedInfo {
    pub id: String,
    #[serde(rename = "projectID")]
    pub project_id: String,
    pub action: String,
    pub resource: String,
    pub time: PermissionSavedTime,
}

/// `PATCH /api/permission/saved/:id` 的请求体；省略的字段保持原值。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PermissionSavedUpdate {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resource: Option<String>,
}

/// 权限规则的判定结果。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PermissionEffect {
    Allow,
    Deny,
    Ask,
}

/// 一条工具权限规则；规则集按顺序匹配，后匹配者优先。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PermissionRule {
    pub action: String,
    pub resource: String,
    pub effect: PermissionEffect,
}

/// 有序的权限规则集。
pub type PermissionRuleset = Vec<PermissionRule>;

/// 权限请求的来源；当前只有工具调用发起一种。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PermissionSource {
    Tool {
        #[serde(rename = "messageID")]
        message_id: String,
        id: String,
    },
}
