// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 本地服务的核心接口封装：会话、配置、provider、模型、凭据、权限与事件订阅。

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use protocol::agent::AgentInfo;
use protocol::command::{CommandInfo, CommandRequest};
use protocol::config::{ConfigEntry, ConfigPatch, ShellOption};
use protocol::credential::{CredentialCreateInput, CredentialEntry};
use protocol::diff::FileDiffInfo;
use protocol::form::{FormAnswer, FormCreateRequest, FormDetail, FormInfo, FormReplyRequest};
use protocol::id::{CredentialId, FormId, MessageId, PermissionId, PluginId, SessionId};
use protocol::queue::{QueueDelivery, QueueInfo, QueueUpdateRequest};
use protocol::integration::{
    CommandConnectInput, ExternalConnectInput, IntegrationAttempt, IntegrationAttemptStatus,
    IntegrationCommandAttempt, IntegrationCommandAttemptStatus, IntegrationInfo, KeyConnectInput,
    OAuthCompleteInput, OAuthConnectInput,
};
use protocol::location::LocationResponse;
use protocol::message::{
    Message, MessageOrder, Role, SessionMessagesQuery, SessionMessagesResponse,
};
use protocol::model::{ModelInfo, ModelRef, ProviderId, ProviderInfo};
use protocol::permission::{
    PermissionAskRequest, PermissionAskResponse, PermissionReply, PermissionReplyRequest,
    PermissionRequest, PermissionSavedInfo, PermissionSavedUpdate,
};
use protocol::plugin::{
    GuiBundle, InboxIdRequest, InboxPublish, InboxPublishResponse, InboxRecord,
    PluginBundleRequest, PluginCheckRequest, PluginIdRequest, PluginIdResponse, PluginInfo,
    PluginInstallResponse, PluginLocalEntry, PluginReadmeResponse, PluginUninstallResponse,
    PluginUpdateRequest,
};
use protocol::provider::{ProviderModelsEntry, ProviderModelsInput, ProviderModelsResponse};
use protocol::server::{PairingCode, PairingSession, ServerInfo};
use protocol::session::{
    SessionAgentRequest, SessionCompactionRequest, SessionCreateRequest, SessionInfo,
    SessionLogEntry, SessionModelRequest, SessionPromptRequest, SessionSnapshot,
    SessionUpdateRequest,
};
use reqwest::header::{ACCEPT, AUTHORIZATION, HeaderMap, HeaderValue};
use serde::{Deserialize, Serialize};

use crate::error::ClientError;
use crate::events::{EventStream, LogStream};
use crate::transport;

/// 调用本地 `server` 的 HTTP/SSE 客户端。
#[derive(Clone)]
pub struct Client {
    http: reqwest::Client,
    base_url: String,
}

impl Client {
    /// 按服务地址创建客户端；末尾的 `/` 会被去掉。
    pub fn new(base_url: impl Into<String>) -> Self {
        Self::with_password(base_url, None)
    }

    /// 按服务地址与可选 Basic 密码创建客户端；所有请求都会携带凭据。
    pub fn with_password(base_url: impl Into<String>, password: Option<String>) -> Self {
        let http = match password {
            Some(password) => {
                let encoded = STANDARD.encode(format!("vulkara:{password}"));
                let mut headers = HeaderMap::new();
                let value = HeaderValue::from_str(&format!("Basic {encoded}"))
                    .expect("basic auth header contains only ASCII");
                headers.insert(AUTHORIZATION, value);
                reqwest::Client::builder()
                    .default_headers(headers)
                    .build()
                    .expect("build HTTP client")
            }
            None => reqwest::Client::new(),
        };
        Self {
            http,
            base_url: transport::normalize_base_url(base_url.into()),
        }
    }

    fn url(&self, path: &str) -> String {
        format!("{}{}", self.base_url, path)
    }

    /// 带查询参数的 URL；参数值按 URL 查询串编码。
    fn url_with_query(&self, path: &str, params: &[(&str, String)]) -> String {
        let base = self.url(path);
        if params.is_empty() {
            return base;
        }
        let Ok(mut url) = reqwest::Url::parse(&base) else {
            return base;
        };
        {
            let mut pairs = url.query_pairs_mut();
            for (key, value) in params {
                pairs.append_pair(key, value);
            }
        }
        url.into()
    }

    /// `GET /api/info`：服务名称与版本。
    pub async fn info(&self) -> Result<ServerInfo, ClientError> {
        let response = transport::send(self.http.get(self.url("/api/info"))).await?;
        transport::read_json(response).await
    }

    /// `POST /api/pair`：创建短期一次性配对码。
    pub async fn pair(&self) -> Result<PairingCode, ClientError> {
        let response = transport::send(self.http.post(self.url("/api/pair"))).await?;
        transport::read_json(response).await
    }

    /// `GET /auth/connect/:code`：兑换配对码获取会话 token。
    pub async fn connect(&self, code: &str) -> Result<PairingSession, ClientError> {
        let mut url = reqwest::Url::parse(&self.url("/auth/connect"))
            .map_err(|error| ClientError::Transport(error.to_string()))?;
        url.path_segments_mut()
            .map_err(|_| ClientError::Transport("invalid server URL".to_owned()))?
            .push(code);
        let response = transport::send(self.http.get(url)).await?;
        transport::read_json(response).await
    }

    /// `POST /api/session`：新建会话。
    pub async fn create_session(&self, title: Option<String>) -> Result<SessionInfo, ClientError> {
        let request = self
            .http
            .post(self.url("/api/session"))
            .json(&CreateSessionRequest { title });
        let response = transport::send(request).await?;
        transport::read_json(response).await
    }

    /// `POST /api/session`：按完整请求体新建会话。
    pub async fn create_session_with(
        &self,
        request: &SessionCreateRequest,
    ) -> Result<SessionInfo, ClientError> {
        let request = self.http.post(self.url("/api/session")).json(request);
        let response = transport::send(request).await?;
        transport::read_json(response).await
    }

    /// `GET /api/session`：列出全部会话。
    pub async fn list_sessions(&self) -> Result<Vec<SessionInfo>, ClientError> {
        let response = transport::send(self.http.get(self.url("/api/session"))).await?;
        transport::read_json(response).await
    }

    /// `GET /api/session/:session_id`：读取会话快照。
    pub async fn get_session(
        &self,
        session_id: &SessionId,
    ) -> Result<SessionSnapshot, ClientError> {
        let path = format!("/api/session/{}", session_id.as_str());
        let response = transport::send(self.http.get(self.url(&path))).await?;
        transport::read_json(response).await
    }

    /// `PATCH /api/session/:session_id`：更新会话属性。
    pub async fn update_session(
        &self,
        session_id: &SessionId,
        update: &SessionUpdateRequest,
    ) -> Result<(), ClientError> {
        let path = format!("/api/session/{}", session_id.as_str());
        let request = self.http.patch(self.url(&path)).json(update);
        transport::send(request).await?;
        Ok(())
    }

    /// `POST /api/session/:session_id/agent`：切换会话代理。
    pub async fn switch_agent(
        &self,
        session_id: &SessionId,
        agent: &str,
    ) -> Result<(), ClientError> {
        let path = format!("/api/session/{}/agent", session_id.as_str());
        let request = self.http.post(self.url(&path)).json(&SessionAgentRequest {
            agent: agent.to_owned(),
        });
        transport::send(request).await?;
        Ok(())
    }

    /// `POST /api/session/:session_id/model`：切换会话模型。
    pub async fn switch_model(
        &self,
        session_id: &SessionId,
        model: &ModelRef,
    ) -> Result<(), ClientError> {
        let path = format!("/api/session/{}/model", session_id.as_str());
        let request = self.http.post(self.url(&path)).json(&SessionModelRequest {
            model: model.clone(),
        });
        transport::send(request).await?;
        Ok(())
    }

    /// `GET /api/session/:session_id/context`：读取压缩后的有效上下文。
    pub async fn session_context(
        &self,
        session_id: &SessionId,
    ) -> Result<Vec<Message>, ClientError> {
        let path = format!("/api/session/{}/context", session_id.as_str());
        let response = transport::send(self.http.get(self.url(&path))).await?;
        transport::read_json(response).await
    }

    /// `GET /api/session/:session_id/diff`：读取回合文件差异。
    pub async fn session_diff(
        &self,
        session_id: &SessionId,
        from: Option<&MessageId>,
        to: Option<&MessageId>,
    ) -> Result<Vec<FileDiffInfo>, ClientError> {
        let path = format!("/api/session/{}/diff", session_id.as_str());
        let mut params: Vec<(&str, String)> = Vec::new();
        if let Some(from) = from {
            params.push(("from", from.as_str().to_owned()));
        }
        if let Some(to) = to {
            params.push(("to", to.as_str().to_owned()));
        }
        let url = self.url_with_query(&path, &params);
        let response = transport::send(self.http.get(url)).await?;
        transport::read_json(response).await
    }

    /// `POST /api/session/:session_id/prompt`：提交用户提示词。
    pub async fn submit_prompt(
        &self,
        session_id: &SessionId,
        text: &str,
    ) -> Result<(), ClientError> {
        let path = format!("/api/session/{}/prompt", session_id.as_str());
        let request = self
            .http
            .post(self.url(&path))
            .json(&PromptRequest { text });
        transport::send(request).await?;
        Ok(())
    }

    /// `POST /api/session/:session_id/prompt`：提交带完整载荷的提示词。
    pub async fn submit_prompt_request(
        &self,
        session_id: &SessionId,
        request: &SessionPromptRequest,
    ) -> Result<(), ClientError> {
        let path = format!("/api/session/{}/prompt", session_id.as_str());
        let request = self.http.post(self.url(&path)).json(request);
        transport::send(request).await?;
        Ok(())
    }

    /// `POST /api/session/:session_id/compact`：请求压缩会话历史。
    pub async fn compact_session(
        &self,
        session_id: &SessionId,
        request: &SessionCompactionRequest,
    ) -> Result<QueueInfo, ClientError> {
        let path = format!("/api/session/{}/compact", session_id.as_str());
        let request = self.http.post(self.url(&path)).json(request);
        let response = transport::send(request).await?;
        transport::read_json(response).await
    }

    /// `GET /api/session/:session_id/queue`：列出运行中等待队列。
    pub async fn list_queue(&self, session_id: &SessionId) -> Result<Vec<QueueInfo>, ClientError> {
        let path = format!("/api/session/{}/queue", session_id.as_str());
        let response = transport::send(self.http.get(self.url(&path))).await?;
        transport::read_json(response).await
    }

    /// `DELETE /api/session/:session_id/queue/:queue_id`：取消队列条目。
    pub async fn cancel_queue(
        &self,
        session_id: &SessionId,
        queue_id: &MessageId,
    ) -> Result<(), ClientError> {
        let path = format!(
            "/api/session/{}/queue/{}",
            session_id.as_str(),
            queue_id.as_str()
        );
        let url = self.url(&path);
        transport::send(self.http.delete(url)).await?;
        Ok(())
    }

    /// `PATCH /api/session/:session_id/queue/:queue_id`：修改条目投递方式。
    pub async fn update_queue(
        &self,
        session_id: &SessionId,
        queue_id: &MessageId,
        delivery: QueueDelivery,
    ) -> Result<(), ClientError> {
        let path = format!(
            "/api/session/{}/queue/{}",
            session_id.as_str(),
            queue_id.as_str()
        );
        let request = self
            .http
            .patch(self.url(&path))
            .json(&QueueUpdateRequest { delivery });
        transport::send(request).await?;
        Ok(())
    }

    /// `GET /api/form`：列出全部等待中的表单。
    pub async fn list_all_forms(&self) -> Result<Vec<FormInfo>, ClientError> {
        let response = transport::send(self.http.get(self.url("/api/form"))).await?;
        let parsed: LocationResponse<Vec<FormInfo>> = transport::read_json(response).await?;
        Ok(parsed.data)
    }

    /// `GET /api/session/:session_id/form`：列出会话等待中的表单。
    pub async fn list_forms(
        &self,
        session_id: &SessionId,
    ) -> Result<Vec<FormInfo>, ClientError> {
        let path = format!("/api/session/{}/form", session_id.as_str());
        let response = transport::send(self.http.get(self.url(&path))).await?;
        let parsed: DataResponse<Vec<FormInfo>> = transport::read_json(response).await?;
        Ok(parsed.data)
    }

    /// `POST /api/session/:session_id/form`：创建外部表单。
    pub async fn create_form(
        &self,
        session_id: &SessionId,
        request: &FormCreateRequest,
    ) -> Result<FormInfo, ClientError> {
        let path = format!("/api/session/{}/form", session_id.as_str());
        let builder = self.http.post(self.url(&path)).json(request);
        let response = transport::send(builder).await?;
        let parsed: DataResponse<FormInfo> = transport::read_json(response).await?;
        Ok(parsed.data)
    }

    /// `GET /api/session/:session_id/form/:form_id`：读取表单定义与状态。
    pub async fn get_form(
        &self,
        session_id: &SessionId,
        form_id: &FormId,
    ) -> Result<FormDetail, ClientError> {
        let path = format!(
            "/api/session/{}/form/{}",
            session_id.as_str(),
            form_id.as_str()
        );
        let response = transport::send(self.http.get(self.url(&path))).await?;
        let parsed: DataResponse<FormDetail> = transport::read_json(response).await?;
        Ok(parsed.data)
    }

    /// `POST /api/session/:session_id/form/:form_id/reply`：答复表单。
    pub async fn reply_form(
        &self,
        session_id: &SessionId,
        form_id: &FormId,
        answer: &FormAnswer,
    ) -> Result<(), ClientError> {
        let path = format!(
            "/api/session/{}/form/{}/reply",
            session_id.as_str(),
            form_id.as_str()
        );
        let request = FormReplyRequest {
            answer: answer.clone(),
        };
        let builder = self.http.post(self.url(&path)).json(&request);
        transport::send(builder).await?;
        Ok(())
    }

    /// `DELETE /api/session/:session_id/form/:form_id`：取消表单。
    pub async fn cancel_form(
        &self,
        session_id: &SessionId,
        form_id: &FormId,
        message: Option<&str>,
    ) -> Result<(), ClientError> {
        let path = format!(
            "/api/session/{}/form/{}",
            session_id.as_str(),
            form_id.as_str()
        );
        let url = match message {
            Some(message) => self.url_with_query(&path, &[("message", message.to_owned())]),
            None => self.url(&path),
        };
        transport::send(self.http.delete(url)).await?;
        Ok(())
    }

    /// `POST /api/session/:session_id/command`：执行斜杠命令。
    pub async fn run_command(
        &self,
        session_id: &SessionId,
        request: &CommandRequest,
    ) -> Result<(), ClientError> {
        let path = format!("/api/session/{}/command", session_id.as_str());
        let request = self.http.post(self.url(&path)).json(request);
        transport::send(request).await?;
        Ok(())
    }

    /// `POST /api/session/:session_id/interrupt`：取消当前回合。
    pub async fn cancel_turn(&self, session_id: &SessionId) -> Result<(), ClientError> {
        let path = format!("/api/session/{}/interrupt", session_id.as_str());
        transport::send(self.http.post(self.url(&path))).await?;
        Ok(())
    }

    /// `GET /api/agent`：列出可用代理。
    pub async fn list_agents(&self) -> Result<Vec<AgentInfo>, ClientError> {
        let response = transport::send(self.http.get(self.url("/api/agent"))).await?;
        transport::read_json(response).await
    }

    /// `GET /api/agent/:agent_id`：读取单个代理。
    pub async fn get_agent(&self, agent_id: &str) -> Result<AgentInfo, ClientError> {
        let path = format!("/api/agent/{agent_id}");
        let response = transport::send(self.http.get(self.url(&path))).await?;
        transport::read_json(response).await
    }

    /// `GET /api/command`：列出可用斜杠命令。
    pub async fn list_commands(&self) -> Result<Vec<CommandInfo>, ClientError> {
        let response = transport::send(self.http.get(self.url("/api/command"))).await?;
        transport::read_json(response).await
    }

    /// `GET /api/experimental/session/:session_id/log`：一次性回放会话日志。
    pub async fn session_log(
        &self,
        session_id: &SessionId,
        after: i64,
    ) -> Result<Vec<SessionLogEntry>, ClientError> {
        let path = format!("/api/experimental/session/{}/log", session_id.as_str());
        let params = [("after", after.to_string())];
        let url = self.url_with_query(&path, &params);
        let request = self.http.get(url).header(ACCEPT, "text/event-stream");
        let response = transport::send(request).await?;
        transport::read_sse_json(response).await
    }

    /// `GET /api/experimental/session/:session_id/log?follow=true`：跟随会话日志。
    pub async fn subscribe_session_log(
        &self,
        session_id: &SessionId,
        after: i64,
    ) -> Result<LogStream, ClientError> {
        let path = format!("/api/experimental/session/{}/log", session_id.as_str());
        let params = [("after", after.to_string()), ("follow", "true".to_owned())];
        let url = self.url_with_query(&path, &params);
        let request = self.http.get(url).header(ACCEPT, "text/event-stream");
        let response = transport::send(request).await?;
        Ok(LogStream::new(response.bytes_stream()))
    }

    /// `POST /api/session/:session_id/permission/:request_id/reply`：
    /// 答复挂起的权限请求。
    pub async fn resolve_permission(
        &self,
        session_id: &SessionId,
        request_id: &PermissionId,
        reply: PermissionReply,
    ) -> Result<(), ClientError> {
        self.reply_permission(session_id, request_id, reply, None)
            .await
    }

    /// `POST /api/session/:session_id/permission/:request_id/reply`：
    /// 带可选反馈文本答复挂起的权限请求。
    pub async fn reply_permission(
        &self,
        session_id: &SessionId,
        request_id: &PermissionId,
        reply: PermissionReply,
        message: Option<String>,
    ) -> Result<(), ClientError> {
        let path = format!(
            "/api/session/{}/permission/{}/reply",
            session_id.as_str(),
            request_id.as_str()
        );
        let body = PermissionReplyRequest {
            decision: reply,
            message,
        };
        let request = self.http.post(self.url(&path)).json(&body);
        transport::send(request).await?;
        Ok(())
    }

    /// `GET /api/permission/request`：列出全部挂起权限请求。
    pub async fn list_permission_requests(
        &self,
        directory: Option<&str>,
    ) -> Result<LocationResponse<Vec<PermissionRequest>>, ClientError> {
        let url = self.url_with_query("/api/permission/request", &location_params(directory));
        let response = transport::send(self.http.get(url)).await?;
        transport::read_json(response).await
    }

    /// `GET /api/session/:session_id/permission`：列出会话的挂起请求。
    pub async fn list_session_permissions(
        &self,
        session_id: &SessionId,
    ) -> Result<Vec<PermissionRequest>, ClientError> {
        let path = format!("/api/session/{}/permission", session_id.as_str());
        let response = transport::send(self.http.get(self.url(&path))).await?;
        let parsed: DataResponse<Vec<PermissionRequest>> = transport::read_json(response).await?;
        Ok(parsed.data)
    }

    /// `GET /api/session/:session_id/permission/:request_id`：读取单条挂起请求。
    pub async fn get_session_permission(
        &self,
        session_id: &SessionId,
        request_id: &PermissionId,
    ) -> Result<PermissionRequest, ClientError> {
        let path = format!(
            "/api/session/{}/permission/{}",
            session_id.as_str(),
            request_id.as_str()
        );
        let response = transport::send(self.http.get(self.url(&path))).await?;
        let parsed: DataResponse<PermissionRequest> = transport::read_json(response).await?;
        Ok(parsed.data)
    }

    /// `POST /api/session/:session_id/permission`：评估并创建权限请求。
    pub async fn ask_permission(
        &self,
        session_id: &SessionId,
        request: &PermissionAskRequest,
    ) -> Result<PermissionAskResponse, ClientError> {
        let path = format!("/api/session/{}/permission", session_id.as_str());
        let builder = self.http.post(self.url(&path)).json(request);
        let response = transport::send(builder).await?;
        let parsed: DataResponse<PermissionAskResponse> = transport::read_json(response).await?;
        Ok(parsed.data)
    }

    /// `GET /api/permission/saved`：列出已保存的允许规则。
    pub async fn list_saved_permissions(
        &self,
        project_id: Option<&str>,
    ) -> Result<Vec<PermissionSavedInfo>, ClientError> {
        let params: Vec<(&str, String)> = project_id
            .map(|id| vec![("projectID", id.to_owned())])
            .unwrap_or_default();
        let url = self.url_with_query("/api/permission/saved", &params);
        let response = transport::send(self.http.get(url)).await?;
        let parsed: DataResponse<Vec<PermissionSavedInfo>> = transport::read_json(response).await?;
        Ok(parsed.data)
    }

    /// `PATCH /api/permission/saved/:id`：修改已保存的允许规则。
    pub async fn update_saved_permission(
        &self,
        id: &str,
        update: &PermissionSavedUpdate,
    ) -> Result<PermissionSavedInfo, ClientError> {
        let path = format!("/api/permission/saved/{id}");
        let request = self.http.patch(self.url(&path)).json(update);
        let response = transport::send(request).await?;
        let parsed: DataResponse<PermissionSavedInfo> = transport::read_json(response).await?;
        Ok(parsed.data)
    }

    /// `DELETE /api/permission/saved/:id`：删除已保存的允许规则。
    pub async fn remove_saved_permission(&self, id: &str) -> Result<(), ClientError> {
        let path = format!("/api/permission/saved/{id}");
        let request = self.http.delete(self.url(&path));
        transport::send(request).await?;
        Ok(())
    }

    /// `GET /api/session/:session_id/message`：分页读取会话消息。
    pub async fn session_messages(
        &self,
        session_id: &SessionId,
        query: &SessionMessagesQuery,
    ) -> Result<SessionMessagesResponse, ClientError> {
        let path = format!("/api/session/{}/message", session_id.as_str());
        let mut params: Vec<(&str, String)> = Vec::new();
        if let Some(limit) = query.limit {
            params.push(("limit", limit.to_string()));
        }
        if let Some(order) = query.order {
            let value = match order {
                MessageOrder::Asc => "asc",
                MessageOrder::Desc => "desc",
            };
            params.push(("order", value.to_owned()));
        }
        if let Some(cursor) = &query.cursor {
            params.push(("cursor", cursor.clone()));
        }
        if let Some(role) = query.role {
            let value = match role {
                Role::System => "system",
                Role::User => "user",
                Role::Assistant => "assistant",
                Role::Tool => "tool",
            };
            params.push(("type", value.to_owned()));
        }
        if let Some(summary) = query.summary {
            params.push(("summary", summary.to_string()));
        }
        let url = self.url_with_query(&path, &params);
        let response = transport::send(self.http.get(url)).await?;
        transport::read_json(response).await
    }

    /// `GET /api/event`：订阅服务端事件流。
    pub async fn subscribe(&self) -> Result<EventStream, ClientError> {
        let request = self
            .http
            .get(self.url("/api/event"))
            .header(ACCEPT, "text/event-stream");
        let response = transport::send(request).await?;
        Ok(EventStream::new(response.bytes_stream()))
    }

    /// `GET /api/config`：读取配置来源列表。
    pub async fn get_config(
        &self,
        directory: Option<&str>,
    ) -> Result<Vec<ConfigEntry>, ClientError> {
        let url = self.url_with_query("/api/config", &location_params(directory));
        let response = transport::send(self.http.get(url)).await?;
        transport::read_json(response).await
    }

    /// `GET /api/config/shell`：列出可用 shell。
    pub async fn list_shells(&self) -> Result<Vec<ShellOption>, ClientError> {
        let response = transport::send(self.http.get(self.url("/api/config/shell"))).await?;
        transport::read_json(response).await
    }

    /// `PATCH /api/experimental/config`：写入全局配置补丁。
    pub async fn update_config(&self, patch: &ConfigPatch) -> Result<(), ClientError> {
        let request = self
            .http
            .patch(self.url("/api/experimental/config"))
            .json(patch);
        transport::send(request).await?;
        Ok(())
    }

    /// `GET /api/provider`：列出可用 provider。
    pub async fn list_providers(
        &self,
        directory: Option<&str>,
    ) -> Result<LocationResponse<Vec<ProviderInfo>>, ClientError> {
        let url = self.url_with_query("/api/provider", &location_params(directory));
        let response = transport::send(self.http.get(url)).await?;
        transport::read_json(response).await
    }

    /// `GET /api/provider/:provider_id`：读取单个 provider。
    pub async fn get_provider(
        &self,
        provider_id: &ProviderId,
        directory: Option<&str>,
    ) -> Result<LocationResponse<ProviderInfo>, ClientError> {
        let path = format!("/api/provider/{}", provider_id.as_str());
        let url = self.url_with_query(&path, &location_params(directory));
        let response = transport::send(self.http.get(url)).await?;
        transport::read_json(response).await
    }

    /// `POST /api/experimental/provider/models`：探测 OpenAI 兼容端点的模型列表。
    pub async fn list_provider_models(
        &self,
        input: &ProviderModelsInput,
    ) -> Result<Vec<ProviderModelsEntry>, ClientError> {
        let request = self
            .http
            .post(self.url("/api/experimental/provider/models"))
            .json(input);
        let response = transport::send(request).await?;
        let parsed: ProviderModelsResponse = transport::read_json(response).await?;
        Ok(parsed.data)
    }

    /// `GET /api/model`：列出可用模型；`types` 可重复传给服务端。
    pub async fn list_models(
        &self,
        types: Option<&[String]>,
        directory: Option<&str>,
    ) -> Result<LocationResponse<Vec<ModelInfo>>, ClientError> {
        let mut params = location_params(directory);
        if let Some(types) = types {
            for kind in types {
                params.push(("types", kind.clone()));
            }
        }
        let url = self.url_with_query("/api/model", &params);
        let response = transport::send(self.http.get(url)).await?;
        transport::read_json(response).await
    }

    /// `GET /api/model/default`：读取默认模型。
    pub async fn default_model(
        &self,
        directory: Option<&str>,
    ) -> Result<LocationResponse<Option<ModelInfo>>, ClientError> {
        let url = self.url_with_query("/api/model/default", &location_params(directory));
        let response = transport::send(self.http.get(url)).await?;
        transport::read_json(response).await
    }

    /// `GET /api/credential`：列出全部凭据。
    pub async fn list_credentials(&self) -> Result<Vec<CredentialEntry>, ClientError> {
        let response = transport::send(self.http.get(self.url("/api/credential"))).await?;
        let parsed: CredentialListResponse = transport::read_json(response).await?;
        Ok(parsed.data)
    }

    /// `POST /api/credential`：创建凭据。
    pub async fn create_credential(
        &self,
        input: &CredentialCreateInput,
    ) -> Result<CredentialEntry, ClientError> {
        let request = self.http.post(self.url("/api/credential")).json(input);
        let response = transport::send(request).await?;
        let parsed: CredentialCreateResponse = transport::read_json(response).await?;
        Ok(parsed.data)
    }

    /// `PATCH /api/credential/:credential_id`：只更新凭据标签。
    pub async fn update_credential(
        &self,
        credential_id: &CredentialId,
        label: &str,
    ) -> Result<(), ClientError> {
        let path = format!("/api/credential/{}", credential_id.as_str());
        let request = self
            .http
            .patch(self.url(&path))
            .json(&CredentialLabelRequest { label });
        transport::send(request).await?;
        Ok(())
    }

    /// `POST /api/credential/:credential_id/activate`：激活凭据。
    pub async fn activate_credential(
        &self,
        credential_id: &CredentialId,
    ) -> Result<(), ClientError> {
        let path = format!("/api/credential/{}/activate", credential_id.as_str());
        transport::send(self.http.post(self.url(&path))).await?;
        Ok(())
    }

    /// `DELETE /api/credential/:credential_id`：删除凭据。
    pub async fn delete_credential(&self, credential_id: &CredentialId) -> Result<(), ClientError> {
        let path = format!("/api/credential/{}", credential_id.as_str());
        transport::send(self.http.delete(self.url(&path))).await?;
        Ok(())
    }

    /// `GET /api/integration`：列出集成及其方法与连接。
    pub async fn list_integrations(
        &self,
        directory: Option<&str>,
    ) -> Result<LocationResponse<Vec<IntegrationInfo>>, ClientError> {
        let url = self.url_with_query("/api/integration", &location_params(directory));
        let response = transport::send(self.http.get(url)).await?;
        transport::read_json(response).await
    }

    /// `GET /api/integration/:integration_id`：读取单个集成。
    pub async fn get_integration(
        &self,
        integration_id: &str,
        directory: Option<&str>,
    ) -> Result<LocationResponse<IntegrationInfo>, ClientError> {
        let path = format!("/api/integration/{}", encode_path(integration_id));
        let url = self.url_with_query(&path, &location_params(directory));
        let response = transport::send(self.http.get(url)).await?;
        transport::read_json(response).await
    }

    /// `POST /api/integration/:integration_id/connect/key`：保存 API 密钥。
    pub async fn connect_integration_key(
        &self,
        integration_id: &str,
        input: &KeyConnectInput,
    ) -> Result<(), ClientError> {
        let path = format!(
            "/api/integration/{}/connect/key",
            encode_path(integration_id)
        );
        let request = self.http.post(self.url(&path)).json(input);
        transport::send(request).await?;
        Ok(())
    }

    /// `POST /api/integration/:integration_id/connect/external`：保存外部凭据。
    pub async fn connect_integration_external(
        &self,
        integration_id: &str,
        input: &ExternalConnectInput,
    ) -> Result<(), ClientError> {
        let path = format!(
            "/api/integration/{}/connect/external",
            encode_path(integration_id)
        );
        let request = self.http.post(self.url(&path)).json(input);
        transport::send(request).await?;
        Ok(())
    }

    /// `POST /api/integration/:integration_id/connect/oauth`：发起 OAuth 尝试。
    pub async fn connect_integration_oauth(
        &self,
        integration_id: &str,
        input: &OAuthConnectInput,
        directory: Option<&str>,
    ) -> Result<LocationResponse<IntegrationAttempt>, ClientError> {
        let path = format!(
            "/api/integration/{}/connect/oauth",
            encode_path(integration_id)
        );
        let url = self.url_with_query(&path, &location_params(directory));
        let request = self.http.post(url).json(input);
        let response = transport::send(request).await?;
        transport::read_json(response).await
    }

    /// `GET /api/integration/:id/connect/oauth/:attempt_id`：查询 OAuth 尝试状态。
    pub async fn oauth_attempt_status(
        &self,
        integration_id: &str,
        attempt_id: &str,
        directory: Option<&str>,
    ) -> Result<LocationResponse<IntegrationAttemptStatus>, ClientError> {
        let path = format!(
            "/api/integration/{}/connect/oauth/{}",
            encode_path(integration_id),
            encode_path(attempt_id)
        );
        let url = self.url_with_query(&path, &location_params(directory));
        let response = transport::send(self.http.get(url)).await?;
        transport::read_json(response).await
    }

    /// `POST /api/integration/:id/connect/oauth/:attempt_id/complete`：完成 OAuth 尝试。
    pub async fn complete_oauth_attempt(
        &self,
        integration_id: &str,
        attempt_id: &str,
        input: &OAuthCompleteInput,
        directory: Option<&str>,
    ) -> Result<(), ClientError> {
        let path = format!(
            "/api/integration/{}/connect/oauth/{}/complete",
            encode_path(integration_id),
            encode_path(attempt_id)
        );
        let url = self.url_with_query(&path, &location_params(directory));
        let request = self.http.post(url).json(input);
        transport::send(request).await?;
        Ok(())
    }

    /// `DELETE /api/integration/:id/connect/oauth/:attempt_id`：取消 OAuth 尝试。
    pub async fn cancel_oauth_attempt(
        &self,
        integration_id: &str,
        attempt_id: &str,
        directory: Option<&str>,
    ) -> Result<(), ClientError> {
        let path = format!(
            "/api/integration/{}/connect/oauth/{}",
            encode_path(integration_id),
            encode_path(attempt_id)
        );
        let url = self.url_with_query(&path, &location_params(directory));
        transport::send(self.http.delete(url)).await?;
        Ok(())
    }

    /// `POST /api/integration/:integration_id/connect/command`：启动命令认证。
    pub async fn connect_integration_command(
        &self,
        integration_id: &str,
        input: &CommandConnectInput,
        directory: Option<&str>,
    ) -> Result<LocationResponse<IntegrationCommandAttempt>, ClientError> {
        let path = format!(
            "/api/integration/{}/connect/command",
            encode_path(integration_id)
        );
        let url = self.url_with_query(&path, &location_params(directory));
        let request = self.http.post(url).json(input);
        let response = transport::send(request).await?;
        transport::read_json(response).await
    }

    /// `GET /api/integration/:id/connect/command/:attempt_id`：查询命令尝试状态。
    pub async fn command_attempt_status(
        &self,
        integration_id: &str,
        attempt_id: &str,
        directory: Option<&str>,
    ) -> Result<LocationResponse<IntegrationCommandAttemptStatus>, ClientError> {
        let path = format!(
            "/api/integration/{}/connect/command/{}",
            encode_path(integration_id),
            encode_path(attempt_id)
        );
        let url = self.url_with_query(&path, &location_params(directory));
        let response = transport::send(self.http.get(url)).await?;
        transport::read_json(response).await
    }

    /// `DELETE /api/integration/:id/connect/command/:attempt_id`：取消命令尝试。
    pub async fn cancel_command_attempt(
        &self,
        integration_id: &str,
        attempt_id: &str,
        directory: Option<&str>,
    ) -> Result<(), ClientError> {
        let path = format!(
            "/api/integration/{}/connect/command/{}",
            encode_path(integration_id),
            encode_path(attempt_id)
        );
        let url = self.url_with_query(&path, &location_params(directory));
        transport::send(self.http.delete(url)).await?;
        Ok(())
    }

    /// `POST /api/experimental/integration/wellknown`：添加 well-known 集成来源。
    pub async fn add_integration_wellknown(&self, url: &str) -> Result<(), ClientError> {
        let request = self
            .http
            .post(self.url("/api/experimental/integration/wellknown"))
            .json(&serde_json::json!({ "url": url }));
        transport::send(request).await?;
        Ok(())
    }

    /// `GET /api/plugin`：列出当前已安装插件。
    pub async fn list_plugins(
        &self,
        directory: Option<&str>,
    ) -> Result<LocationResponse<Vec<PluginInfo>>, ClientError> {
        let url = self.url_with_query("/api/plugin", &location_params(directory));
        let response = transport::send(self.http.get(url)).await?;
        transport::read_json(response).await
    }

    /// `GET /api/plugin/gui`：读取插件的预构建 GUI bundle。
    pub async fn get_plugin_gui(
        &self,
        id: &PluginId,
        directory: Option<&str>,
    ) -> Result<LocationResponse<GuiBundle>, ClientError> {
        let mut params = location_params(directory);
        params.push(("id", id.to_string()));
        let url = self.url_with_query("/api/plugin/gui", &params);
        let response = transport::send(self.http.get(url)).await?;
        transport::read_json(response).await
    }

    /// `POST /api/plugin/check`：检查插件包更新。
    pub async fn check_plugins(
        &self,
        request: &PluginCheckRequest,
        directory: Option<&str>,
    ) -> Result<LocationResponse<Vec<PluginInfo>>, ClientError> {
        let url = self.url_with_query("/api/plugin/check", &location_params(directory));
        let request = self.http.post(url).json(request);
        let response = transport::send(request).await?;
        transport::read_json(response).await
    }

    /// `POST /api/plugin/update`：更新插件包。
    pub async fn update_plugins(
        &self,
        request: &PluginUpdateRequest,
        directory: Option<&str>,
    ) -> Result<(), ClientError> {
        let url = self.url_with_query("/api/plugin/update", &location_params(directory));
        let request = self.http.post(url).json(request);
        transport::send(request).await?;
        Ok(())
    }

    /// `GET /api/experimental/plugin/local`：列出本地发现目录中的插件包。
    pub async fn local_plugins(
        &self,
        directory: Option<&str>,
    ) -> Result<LocationResponse<Vec<PluginLocalEntry>>, ClientError> {
        let url = self.url_with_query(
            "/api/experimental/plugin/local",
            &location_params(directory),
        );
        let response = transport::send(self.http.get(url)).await?;
        transport::read_json(response).await
    }

    /// `GET /api/experimental/plugin/catalog`：合并本机与注册表插件目录。
    pub async fn catalog_plugins(
        &self,
        directory: Option<&str>,
    ) -> Result<LocationResponse<Vec<PluginLocalEntry>>, ClientError> {
        let url = self.url_with_query(
            "/api/experimental/plugin/catalog",
            &location_params(directory),
        );
        let response = transport::send(self.http.get(url)).await?;
        transport::read_json(response).await
    }

    /// `GET /api/experimental/plugin/readme`：读取注册表发布的插件 README。
    pub async fn plugin_readme(
        &self,
        id: &PluginId,
        version: Option<&str>,
        directory: Option<&str>,
    ) -> Result<LocationResponse<PluginReadmeResponse>, ClientError> {
        let mut params = location_params(directory);
        params.push(("id", id.to_string()));
        if let Some(version) = version {
            params.push(("version", version.to_owned()));
        }
        let url = self.url_with_query("/api/experimental/plugin/readme", &params);
        let response = transport::send(self.http.get(url)).await?;
        transport::read_json(response).await
    }

    /// `POST /api/experimental/plugin/bundle`：安装插件包。
    pub async fn install_plugin(
        &self,
        request: &PluginBundleRequest,
        directory: Option<&str>,
    ) -> Result<LocationResponse<PluginInstallResponse>, ClientError> {
        let url = self.url_with_query(
            "/api/experimental/plugin/bundle",
            &location_params(directory),
        );
        let request = self.http.post(url).json(request);
        let response = transport::send(request).await?;
        transport::read_json(response).await
    }

    /// `POST /api/experimental/plugin/uninstall`：卸载插件包。
    pub async fn uninstall_plugin(
        &self,
        id: &PluginId,
        directory: Option<&str>,
    ) -> Result<LocationResponse<PluginUninstallResponse>, ClientError> {
        let url = self.url_with_query(
            "/api/experimental/plugin/uninstall",
            &location_params(directory),
        );
        let request = self
            .http
            .post(url)
            .json(&PluginIdRequest { id: id.clone() });
        let response = transport::send(request).await?;
        transport::read_json(response).await
    }

    /// `POST /api/experimental/plugin/reload`：重试加载失败的插件。
    pub async fn reload_plugin(
        &self,
        id: &PluginId,
        directory: Option<&str>,
    ) -> Result<LocationResponse<PluginIdResponse>, ClientError> {
        let url = self.url_with_query(
            "/api/experimental/plugin/reload",
            &location_params(directory),
        );
        let request = self
            .http
            .post(url)
            .json(&PluginIdRequest { id: id.clone() });
        let response = transport::send(request).await?;
        transport::read_json(response).await
    }

    /// `POST /api/experimental/plugin/runtime/retry`：重新准备插件运行环境。
    pub async fn runtime_retry(
        &self,
        id: &PluginId,
        directory: Option<&str>,
    ) -> Result<LocationResponse<PluginIdResponse>, ClientError> {
        let url = self.url_with_query(
            "/api/experimental/plugin/runtime/retry",
            &location_params(directory),
        );
        let request = self
            .http
            .post(url)
            .json(&PluginIdRequest { id: id.clone() });
        let response = transport::send(request).await?;
        transport::read_json(response).await
    }

    /// `GET /api/experimental/plugin/inbox`：列出插件 inbox 消息。
    pub async fn plugin_inbox_list(
        &self,
        directory: Option<&str>,
    ) -> Result<LocationResponse<Vec<InboxRecord>>, ClientError> {
        let url = self.url_with_query(
            "/api/experimental/plugin/inbox",
            &location_params(directory),
        );
        let response = transport::send(self.http.get(url)).await?;
        transport::read_json(response).await
    }

    /// `POST /api/experimental/plugin/inbox/publish`：以插件身份发布 inbox 消息。
    pub async fn publish_plugin_inbox(
        &self,
        payload: &InboxPublish,
        directory: Option<&str>,
    ) -> Result<LocationResponse<InboxPublishResponse>, ClientError> {
        let url = self.url_with_query(
            "/api/experimental/plugin/inbox/publish",
            &location_params(directory),
        );
        let request = self.http.post(url).json(payload);
        let response = transport::send(request).await?;
        transport::read_json(response).await
    }

    /// `POST /api/experimental/plugin/inbox/mark`：用户标记消息已读。
    pub async fn mark_plugin_inbox(
        &self,
        id: &str,
        directory: Option<&str>,
    ) -> Result<(), ClientError> {
        let url = self.url_with_query(
            "/api/experimental/plugin/inbox/mark",
            &location_params(directory),
        );
        let request = self
            .http
            .post(url)
            .json(&InboxIdRequest { id: id.to_owned() });
        transport::send(request).await?;
        Ok(())
    }

    /// `POST /api/experimental/plugin/inbox/delete`：用户删除消息。
    pub async fn delete_plugin_inbox(
        &self,
        id: &str,
        directory: Option<&str>,
    ) -> Result<(), ClientError> {
        let url = self.url_with_query(
            "/api/experimental/plugin/inbox/delete",
            &location_params(directory),
        );
        let request = self
            .http
            .post(url)
            .json(&InboxIdRequest { id: id.to_owned() });
        transport::send(request).await?;
        Ok(())
    }
}

fn location_params(directory: Option<&str>) -> Vec<(&'static str, String)> {
    directory
        .map(|directory| vec![("location[directory]", directory.to_owned())])
        .unwrap_or_default()
}

/// 把单个路径段编码为 RFC 3986 安全形式，避免集成 ID 中的 `:`、`/` 破坏路径。
fn encode_path(value: &str) -> String {
    let mut encoded = String::with_capacity(value.len());
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            encoded.push(char::from(byte));
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

#[derive(Serialize)]
struct CreateSessionRequest {
    #[serde(skip_serializing_if = "Option::is_none")]
    title: Option<String>,
}

#[derive(Serialize)]
struct PromptRequest<'a> {
    text: &'a str,
}

#[derive(Serialize)]
struct CredentialLabelRequest<'a> {
    label: &'a str,
}

#[derive(Deserialize)]
struct DataResponse<T> {
    data: T,
}

#[derive(Deserialize)]
struct CredentialListResponse {
    data: Vec<CredentialEntry>,
}

#[derive(Deserialize)]
struct CredentialCreateResponse {
    data: CredentialEntry,
}
