// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 代理与斜杠命令端点：列出代理、读取单个代理与列出命令。

use axum::Json;
use axum::extract::{Path, State};
use kernel::Kernel;
use protocol::agent::AgentInfo;
use protocol::command::CommandInfo;

use crate::error::ApiError;

/// `GET /api/agent`：列出全部可用代理。
pub async fn list_agents(
    State(kernel): State<Kernel>,
) -> Result<Json<Vec<AgentInfo>>, ApiError> {
    Ok(Json(kernel.list_agents().await?))
}

/// `GET /api/agent/{agent_id}`：读取单个代理；不存在返回 404。
pub async fn get_agent(
    State(kernel): State<Kernel>,
    Path(agent_id): Path<String>,
) -> Result<Json<AgentInfo>, ApiError> {
    Ok(Json(kernel.get_agent(agent_id).await?))
}

/// `GET /api/command`：列出全部斜杠命令。
pub async fn list_commands(
    State(kernel): State<Kernel>,
) -> Result<Json<Vec<CommandInfo>>, ApiError> {
    Ok(Json(kernel.list_commands().await?))
}
