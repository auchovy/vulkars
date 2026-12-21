// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 凭据模型（对应 TS `Credential`、`Credential.Entry`、`Credential.CreateInput`）。

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::id::CredentialId;

/// 一条凭据保存的值，按 `type` 区分密钥、OAuth 令牌和外部凭据引用。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum CredentialValue {
    OAuth {
        #[serde(rename = "methodID")]
        method_id: String,
        refresh: String,
        access: String,
        expires: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        metadata: Option<BTreeMap<String, Value>>,
    },
    Key {
        key: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        metadata: Option<BTreeMap<String, Value>>,
    },
    External {
        #[serde(rename = "methodID")]
        method_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        metadata: Option<BTreeMap<String, Value>>,
    },
}

/// 凭据列表条目；`active` 表示该条凭据是所属集成当前选中的一条。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CredentialEntry {
    pub id: CredentialId,
    #[serde(rename = "integrationID")]
    pub integration_id: String,
    pub label: String,
    pub active: bool,
    pub value: CredentialValue,
}

/// 创建凭据的输入；省略 `id` 时由内核生成 `cred_` 标识。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CredentialCreateInput {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<CredentialId>,
    #[serde(rename = "integrationID")]
    pub integration_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    pub value: CredentialValue,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub activate: Option<bool>,
}

/// 更新凭据标签或值；两者都省略时不改动。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CredentialUpdate {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<CredentialValue>,
}
