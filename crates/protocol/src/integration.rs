// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 集成连接模型（对应 TS `Integration`、`Connection` 与 `Form`）。
//!
//! 把集成列表、认证方法、连接投影、表单字段与认证尝试按线缆 JSON 的
//! `type` / `status` 标签组织，供内核、服务端、客户端与界面共用。

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::id::CredentialId;

/// 集成及其认证方法、连接列表。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct IntegrationInfo {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata: Option<BTreeMap<String, Value>>,
    pub methods: Vec<IntegrationMethod>,
    pub connections: Vec<IntegrationConnection>,
}

/// 集成提供的认证方法。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum IntegrationMethod {
    OAuth {
        id: String,
        label: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        form: Option<Vec<FormField>>,
    },
    Command {
        id: String,
        label: String,
        command: Vec<String>,
    },
    Key {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        form: Option<Vec<FormField>>,
    },
    External {
        id: String,
        label: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        form: Option<Vec<FormField>>,
    },
    Env {
        names: Vec<String>,
    },
}

/// 集成的一条连接：已保存凭据或环境变量命中。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum IntegrationConnection {
    Credential {
        id: CredentialId,
        label: String,
        method: ConnectionMethod,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        status: Option<ConnectionStatus>,
    },
    Env {
        name: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        status: Option<ConnectionStatus>,
    },
}

/// 凭据连接保存的认证方式。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConnectionMethod {
    #[serde(rename = "key")]
    Key,
    #[serde(rename = "oauth")]
    OAuth,
    #[serde(rename = "external")]
    External,
}

/// 运行时报告的连接问题。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectionStatus {
    pub status: ConnectionStatusKind,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

/// 连接状态分类。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionStatusKind {
    NeedsAuth,
}

/// 表单字段的非空列表中的一项。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum FormField {
    String {
        key: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        title: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        description: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        required: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        hidden: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        when: Option<Vec<FormWhen>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        format: Option<FormStringFormat>,
        #[serde(rename = "minLength", default, skip_serializing_if = "Option::is_none")]
        min_length: Option<u32>,
        #[serde(rename = "maxLength", default, skip_serializing_if = "Option::is_none")]
        max_length: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pattern: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        placeholder: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        default: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        options: Option<Vec<FormOption>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        custom: Option<bool>,
    },
    Number {
        key: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        title: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        description: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        required: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        hidden: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        when: Option<Vec<FormWhen>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        minimum: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        maximum: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        default: Option<f64>,
    },
    Integer {
        key: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        title: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        description: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        required: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        hidden: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        when: Option<Vec<FormWhen>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        minimum: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        maximum: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        default: Option<f64>,
    },
    Boolean {
        key: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        title: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        description: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        required: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        hidden: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        when: Option<Vec<FormWhen>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        default: Option<bool>,
    },
    Multiselect {
        key: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        title: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        description: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        required: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        hidden: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        when: Option<Vec<FormWhen>>,
        options: Vec<FormOption>,
        #[serde(rename = "minItems", default, skip_serializing_if = "Option::is_none")]
        min_items: Option<u32>,
        #[serde(rename = "maxItems", default, skip_serializing_if = "Option::is_none")]
        max_items: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        custom: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        default: Option<Vec<String>>,
    },
    External {
        key: String,
        url: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        title: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        description: Option<String>,
    },
}

/// 字符串字段的格式约束。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FormStringFormat {
    Email,
    Uri,
    Date,
    #[serde(rename = "date-time")]
    DateTime,
}

/// 字段可见性条件；全部条件成立才激活字段。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FormWhen {
    pub key: String,
    pub op: FormWhenOp,
    pub value: FormWhenValue,
}

/// 条件比较操作。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FormWhenOp {
    Eq,
    Neq,
}

/// 条件比较值。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum FormWhenValue {
    String(String),
    Number(f64),
    Bool(bool),
}

/// 下拉或复选选项。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FormOption {
    pub value: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// 表单答案中的单个值。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum FormValue {
    String(String),
    Number(f64),
    Bool(bool),
    Strings(Vec<String>),
}

/// 字段键到答案值的映射。
pub type FormAnswer = BTreeMap<String, FormValue>;

/// OAuth 尝试的授权模式。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OAuthMode {
    Auto,
    Code,
}

/// 尝试的创建与过期时间（Unix 毫秒）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttemptTime {
    pub created: u64,
    pub expires: u64,
}

/// OAuth 授权尝试的启动响应。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IntegrationAttempt {
    #[serde(rename = "attemptID")]
    pub attempt_id: String,
    pub url: String,
    pub instructions: String,
    pub mode: OAuthMode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paste: Option<bool>,
    pub time: AttemptTime,
}

/// OAuth 尝试的当前状态。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum IntegrationAttemptStatus {
    Pending { time: AttemptTime },
    Complete { time: AttemptTime },
    Failed { message: String, time: AttemptTime },
    Expired { time: AttemptTime },
}

/// 命令认证尝试的启动响应。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IntegrationCommandAttempt {
    #[serde(rename = "attemptID")]
    pub attempt_id: String,
    pub time: AttemptTime,
}

/// 命令认证尝试的当前状态。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum IntegrationCommandAttemptStatus {
    Pending {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        message: Option<String>,
        time: AttemptTime,
    },
    Complete {
        time: AttemptTime,
    },
    Failed {
        message: String,
        time: AttemptTime,
    },
    Expired {
        time: AttemptTime,
    },
}

/// `POST /api/integration/{id}/connect/key` 请求体。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct KeyConnectInput {
    pub key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answer: Option<FormAnswer>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

/// `POST /api/integration/{id}/connect/external` 请求体。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ExternalConnectInput {
    #[serde(rename = "methodID")]
    pub method_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answer: Option<FormAnswer>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

/// `POST /api/integration/{id}/connect/oauth` 请求体。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OAuthConnectInput {
    #[serde(rename = "methodID")]
    pub method_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answer: Option<FormAnswer>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

/// `POST /api/integration/{id}/connect/oauth/{attempt}/complete` 请求体。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct OAuthCompleteInput {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
}

/// `POST /api/integration/{id}/connect/command` 请求体。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CommandConnectInput {
    #[serde(rename = "methodID")]
    pub method_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

/// `POST /api/experimental/integration/wellknown` 请求体。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WellknownAddInput {
    pub url: String,
}
