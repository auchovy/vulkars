// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 插件域端点：插件列表与 GUI bundle、更新检查、本地目录与注册表目录、README、
//! 安装/卸载/重载、运行环境重试与应用 inbox 消息。

use axum::Json;
use axum::extract::rejection::{JsonRejection, QueryRejection};
use axum::extract::{Query, RawQuery, State};
use axum::http::{HeaderMap, StatusCode};
use kernel::Kernel;
use protocol::id::PluginId;
use protocol::location::LocationResponse;
use protocol::plugin::{
    GuiBundle, InboxIdRequest, InboxPublish, InboxPublishResponse, InboxRecord,
    PluginBundleRequest, PluginCheckRequest, PluginIdRequest, PluginIdResponse, PluginInfo,
    PluginInstallResponse, PluginLocalEntry, PluginReadmeResponse, PluginUninstallResponse,
    PluginUpdateRequest,
};
use serde::Deserialize;

use super::{parse_json, parse_query};
use crate::error::ApiError;
use crate::location;

#[derive(Deserialize)]
pub(crate) struct GuiQuery {
    id: PluginId,
}

#[derive(Deserialize)]
pub(crate) struct ReadmeQuery {
    id: PluginId,
    version: Option<String>,
}

/// `GET /api/plugin`：列出当前已安装插件与状态。
pub async fn list_plugins(
    State(kernel): State<Kernel>,
    headers: HeaderMap,
    raw_query: RawQuery,
) -> Result<Json<LocationResponse<Vec<PluginInfo>>>, ApiError> {
    let directory = location::request_directory(&headers, raw_query.0.as_deref());
    let data = kernel.list_plugins().await?;
    Ok(Json(location::response(directory, data)))
}

/// `GET /api/plugin/gui`：读取插件的预构建 GUI bundle。
pub async fn get_plugin_gui(
    State(kernel): State<Kernel>,
    query: Result<Query<GuiQuery>, QueryRejection>,
    headers: HeaderMap,
    raw_query: RawQuery,
) -> Result<Json<LocationResponse<GuiBundle>>, ApiError> {
    let query = parse_query(query)?;
    let directory = location::request_directory(&headers, raw_query.0.as_deref());
    let data = kernel.get_plugin_gui(query.id).await?;
    Ok(Json(location::response(directory, data)))
}

/// `POST /api/plugin/check`：检查单个或全部插件包更新。
pub async fn check_plugins(
    State(kernel): State<Kernel>,
    headers: HeaderMap,
    raw_query: RawQuery,
    body: Result<Json<PluginCheckRequest>, JsonRejection>,
) -> Result<Json<LocationResponse<Vec<PluginInfo>>>, ApiError> {
    let request = parse_json(body)?;
    let directory = location::request_directory(&headers, raw_query.0.as_deref());
    let data = kernel.check_plugins(request).await?;
    Ok(Json(location::response(directory, data)))
}

/// `POST /api/plugin/update`：更新插件包。
pub async fn update_plugins(
    State(kernel): State<Kernel>,
    body: Result<Json<PluginUpdateRequest>, JsonRejection>,
) -> Result<StatusCode, ApiError> {
    let request = parse_json(body)?;
    kernel.update_plugins(request.targets).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `GET /api/experimental/plugin/local`：列出本地发现目录中的插件包。
pub async fn local_plugins(
    State(kernel): State<Kernel>,
    headers: HeaderMap,
    raw_query: RawQuery,
) -> Result<Json<LocationResponse<Vec<PluginLocalEntry>>>, ApiError> {
    let directory = location::request_directory(&headers, raw_query.0.as_deref());
    let data = kernel.local_plugins().await?;
    Ok(Json(location::response(directory, data)))
}

/// `GET /api/experimental/plugin/catalog`：合并本机与注册表插件目录。
pub async fn catalog_plugins(
    State(kernel): State<Kernel>,
    headers: HeaderMap,
    raw_query: RawQuery,
) -> Result<Json<LocationResponse<Vec<PluginLocalEntry>>>, ApiError> {
    let directory = location::request_directory(&headers, raw_query.0.as_deref());
    let data = kernel.catalog_plugins().await?;
    Ok(Json(location::response(directory, data)))
}

/// `GET /api/experimental/plugin/readme`：读取注册表发布的插件 README。
pub async fn plugin_readme(
    State(kernel): State<Kernel>,
    query: Result<Query<ReadmeQuery>, QueryRejection>,
    headers: HeaderMap,
    raw_query: RawQuery,
) -> Result<Json<LocationResponse<PluginReadmeResponse>>, ApiError> {
    let query = parse_query(query)?;
    let directory = location::request_directory(&headers, raw_query.0.as_deref());
    let data = kernel.plugin_readme(query.id, query.version).await?;
    Ok(Json(location::response(directory, data)))
}

/// `POST /api/experimental/plugin/bundle`：安装插件包。
pub async fn install_plugin(
    State(kernel): State<Kernel>,
    headers: HeaderMap,
    raw_query: RawQuery,
    body: Result<Json<PluginBundleRequest>, JsonRejection>,
) -> Result<Json<LocationResponse<PluginInstallResponse>>, ApiError> {
    let request = parse_json(body)?;
    let directory = location::request_directory(&headers, raw_query.0.as_deref());
    let data = kernel.install_plugin(request).await?;
    Ok(Json(location::response(directory, data)))
}

/// `POST /api/experimental/plugin/uninstall`：卸载插件包。
pub async fn uninstall_plugin(
    State(kernel): State<Kernel>,
    headers: HeaderMap,
    raw_query: RawQuery,
    body: Result<Json<PluginIdRequest>, JsonRejection>,
) -> Result<Json<LocationResponse<PluginUninstallResponse>>, ApiError> {
    let request = parse_json(body)?;
    let directory = location::request_directory(&headers, raw_query.0.as_deref());
    let data = kernel.uninstall_plugin(request.id).await?;
    Ok(Json(location::response(directory, data)))
}

/// `POST /api/experimental/plugin/reload`：重试加载失败的插件。
pub async fn reload_plugin(
    State(kernel): State<Kernel>,
    headers: HeaderMap,
    raw_query: RawQuery,
    body: Result<Json<PluginIdRequest>, JsonRejection>,
) -> Result<Json<LocationResponse<PluginIdResponse>>, ApiError> {
    let request = parse_json(body)?;
    let directory = location::request_directory(&headers, raw_query.0.as_deref());
    let data = kernel.reload_plugin(request.id).await?;
    Ok(Json(location::response(directory, data)))
}

/// `POST /api/experimental/plugin/runtime/retry`：重新准备插件运行环境。
pub async fn runtime_retry(
    State(kernel): State<Kernel>,
    headers: HeaderMap,
    raw_query: RawQuery,
    body: Result<Json<PluginIdRequest>, JsonRejection>,
) -> Result<Json<LocationResponse<PluginIdResponse>>, ApiError> {
    let request = parse_json(body)?;
    let directory = location::request_directory(&headers, raw_query.0.as_deref());
    let data = kernel.runtime_retry(request.id).await?;
    Ok(Json(location::response(directory, data)))
}

/// `GET /api/experimental/plugin/inbox`：列出插件 inbox 消息。
pub async fn plugin_inbox_list(
    State(kernel): State<Kernel>,
    headers: HeaderMap,
    raw_query: RawQuery,
) -> Result<Json<LocationResponse<Vec<InboxRecord>>>, ApiError> {
    let directory = location::request_directory(&headers, raw_query.0.as_deref());
    let data = kernel.plugin_inbox_list().await?;
    Ok(Json(location::response(directory, data)))
}

/// `POST /api/experimental/plugin/inbox/publish`：以插件身份发布 inbox 消息。
pub async fn publish_plugin_inbox(
    State(kernel): State<Kernel>,
    headers: HeaderMap,
    raw_query: RawQuery,
    body: Result<Json<InboxPublish>, JsonRejection>,
) -> Result<Json<LocationResponse<InboxPublishResponse>>, ApiError> {
    let payload = parse_json(body)?;
    let directory = location::request_directory(&headers, raw_query.0.as_deref());
    let data = kernel.publish_plugin_inbox(payload).await?;
    Ok(Json(location::response(directory, data)))
}

/// `POST /api/experimental/plugin/inbox/mark`：用户标记消息已读。
pub async fn mark_plugin_inbox(
    State(kernel): State<Kernel>,
    body: Result<Json<InboxIdRequest>, JsonRejection>,
) -> Result<StatusCode, ApiError> {
    let request = parse_json(body)?;
    kernel.mark_plugin_inbox(request.id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /api/experimental/plugin/inbox/delete`：用户删除消息。
pub async fn delete_plugin_inbox(
    State(kernel): State<Kernel>,
    body: Result<Json<InboxIdRequest>, JsonRejection>,
) -> Result<StatusCode, ApiError> {
    let request = parse_json(body)?;
    kernel.delete_plugin_inbox(request.id).await?;
    Ok(StatusCode::NO_CONTENT)
}
