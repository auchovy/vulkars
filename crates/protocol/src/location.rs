// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 位置上下文与带位置包装的响应（对应 TS `Location.Info` 与 `Location.response`）。

use serde::{Deserialize, Serialize};

use crate::id::{ProjectId, WorkspaceId};

/// 当前请求所属项目。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocationProject {
    pub id: ProjectId,
    pub directory: String,
    pub canonical: String,
}

/// 请求所在位置（对应 TS `Location.Info`）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocationInfo {
    pub directory: String,
    #[serde(
        rename = "workspaceID",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub workspace_id: Option<WorkspaceId>,
    pub project: LocationProject,
}

/// 带位置信息的响应包装。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LocationResponse<T> {
    pub location: LocationInfo,
    pub data: T,
}
