// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 配置域端点：配置文档列表、shell 发现与配置更新。

use axum::Json;
use axum::extract::rejection::JsonRejection;
use axum::extract::State;
use axum::http::StatusCode;
use kernel::Kernel;
use protocol::config::{ConfigEntry, ConfigPatch, ShellOption};

use super::parse_json;
use crate::error::ApiError;

/// `GET /api/config`：返回按优先级从低到高排列的配置来源。
pub async fn get_config(
    State(kernel): State<Kernel>,
) -> Result<Json<Vec<ConfigEntry>>, ApiError> {
    Ok(Json(kernel.get_config().await?))
}

/// `GET /api/config/shell`：列出终端与代理执行可用的 shell。
pub async fn list_shells(
    State(kernel): State<Kernel>,
) -> Result<Json<Vec<ShellOption>>, ApiError> {
    Ok(Json(kernel.list_shells().await?))
}

/// `PATCH /api/experimental/config`：把补丁写入全局配置文档。
pub async fn update_config(
    State(kernel): State<Kernel>,
    body: Result<Json<ConfigPatch>, JsonRejection>,
) -> Result<StatusCode, ApiError> {
    let patch = parse_json(body)?;
    kernel.update_config(patch).await?;
    Ok(StatusCode::NO_CONTENT)
}
