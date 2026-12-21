// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 会话域端点：创建/查询/更新会话、提示词、切换、上下文、差异、
//! 消息分页、压缩、待办、命令、事件流与会话日志。

use axum::Json;
use axum::extract::rejection::{JsonRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::Response;
use futures_util::{StreamExt, stream};
use kernel::Kernel;
use protocol::command::CommandRequest;
use protocol::diff::FileDiffInfo;
use protocol::id::{MessageId, SessionId};
use protocol::inbox::{InboxInfo, InboxUpdateRequest};
use protocol::message::{
    Message, SessionMessagesQuery, SessionMessagesResponse,
};
use protocol::session::{
    SessionAgentRequest, SessionCompactionRequest, SessionCreateRequest, SessionInfo,
    SessionModelRequest, SessionPromptRequest, SessionSnapshot, SessionUpdateRequest,
};
use serde::Deserialize;
use tokio::sync::broadcast::error::RecvError;

use super::{parse_json, parse_optional_json, parse_query};
use crate::error::ApiError;
use crate::sse;

#[derive(Deserialize)]
pub(crate) struct DiffQuery {
    from: Option<MessageId>,
    to: Option<MessageId>,
    context: Option<u32>,
}

#[derive(Deserialize)]
pub(crate) struct CancelInboxQuery {
    by: Option<SessionId>,
}

#[derive(Deserialize)]
pub(crate) struct LogQuery {
    #[serde(default)]
    after: i64,
    #[serde(default)]
    follow: bool,
}

/// `POST /api/session`：按完整请求创建会话；空请求体视为默认请求。
pub async fn create_session(
    State(kernel): State<Kernel>,
    body: String,
) -> Result<Json<SessionInfo>, ApiError> {
    let request = parse_optional_json::<SessionCreateRequest>(&body)?;
    Ok(Json(kernel.create_session_with(request).await?))
}

/// `GET /api/session`：列出全部会话。
pub async fn list_sessions(
    State(kernel): State<Kernel>,
) -> Result<Json<Vec<SessionInfo>>, ApiError> {
    Ok(Json(kernel.list_sessions().await?))
}

/// `GET /api/session/{session_id}`：读取会话快照。
pub async fn get_session(
    State(kernel): State<Kernel>,
    Path(session_id): Path<SessionId>,
) -> Result<Json<SessionSnapshot>, ApiError> {
    Ok(Json(kernel.get_session(session_id).await?))
}

/// `PATCH /api/session/{session_id}`：更新会话属性；空请求体视为默认。
pub async fn update_session(
    State(kernel): State<Kernel>,
    Path(session_id): Path<SessionId>,
    body: String,
) -> Result<StatusCode, ApiError> {
    let update = parse_optional_json::<SessionUpdateRequest>(&body)?;
    kernel.update_session(session_id, update).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /api/session/{session_id}/agent`：切换会话代理。
pub async fn switch_agent(
    State(kernel): State<Kernel>,
    Path(session_id): Path<SessionId>,
    body: Result<Json<SessionAgentRequest>, JsonRejection>,
) -> Result<StatusCode, ApiError> {
    let request = parse_json(body)?;
    kernel.switch_agent(session_id, request.agent).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /api/session/{session_id}/model`：切换会话模型。
pub async fn switch_model(
    State(kernel): State<Kernel>,
    Path(session_id): Path<SessionId>,
    body: Result<Json<SessionModelRequest>, JsonRejection>,
) -> Result<StatusCode, ApiError> {
    let request = parse_json(body)?;
    kernel.switch_model(session_id, request.model).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `GET /api/session/{session_id}/context`：返回压缩 checkpoint 后的有效上下文。
pub async fn session_context(
    State(kernel): State<Kernel>,
    Path(session_id): Path<SessionId>,
) -> Result<Json<Vec<Message>>, ApiError> {
    Ok(Json(kernel.session_context(session_id).await?))
}

/// `GET /api/session/{session_id}/message`：分页读取会话消息。
pub async fn session_messages(
    State(kernel): State<Kernel>,
    Path(session_id): Path<SessionId>,
    query: Result<Query<SessionMessagesQuery>, QueryRejection>,
) -> Result<Json<SessionMessagesResponse>, ApiError> {
    let query = parse_query(query)?;
    Ok(Json(kernel.session_messages(session_id, query).await?))
}

/// `GET /api/session/{session_id}/diff`：返回回合文件差异。
pub async fn session_diff(
    State(kernel): State<Kernel>,
    Path(session_id): Path<SessionId>,
    query: Result<Query<DiffQuery>, QueryRejection>,
) -> Result<Json<Vec<FileDiffInfo>>, ApiError> {
    let query = parse_query(query)?;
    let diffs = kernel
        .session_diff(session_id, query.from, query.to, query.context)
        .await?;
    Ok(Json(diffs))
}

/// `POST /api/session/{session_id}/prompt`：提交用户提示词。
pub async fn submit_prompt(
    State(kernel): State<Kernel>,
    Path(session_id): Path<SessionId>,
    body: Result<Json<SessionPromptRequest>, JsonRejection>,
) -> Result<StatusCode, ApiError> {
    let request = parse_json(body)?;
    kernel.submit_prompt_request(session_id, request).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /api/session/{session_id}/compact`：请求压缩会话历史。
pub async fn compact_session(
    State(kernel): State<Kernel>,
    Path(session_id): Path<SessionId>,
    body: String,
) -> Result<Json<InboxInfo>, ApiError> {
    let request = parse_optional_json::<SessionCompactionRequest>(&body)?;
    Ok(Json(kernel.compact_session(session_id, request).await?))
}

/// `GET /api/session/{session_id}/inbox`：列出待办输入队列。
pub async fn list_inbox(
    State(kernel): State<Kernel>,
    Path(session_id): Path<SessionId>,
) -> Result<Json<Vec<InboxInfo>>, ApiError> {
    Ok(Json(kernel.list_inbox(session_id).await?))
}

/// `DELETE /api/session/{session_id}/inbox/{inbox_id}`：取消待办条目。
pub async fn cancel_inbox(
    State(kernel): State<Kernel>,
    Path((session_id, inbox_id)): Path<(SessionId, MessageId)>,
    query: Result<Query<CancelInboxQuery>, QueryRejection>,
) -> Result<StatusCode, ApiError> {
    let query = parse_query(query)?;
    kernel.cancel_inbox(session_id, inbox_id, query.by).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `PATCH /api/session/{session_id}/inbox/{inbox_id}`：修改条目投递方式。
pub async fn update_inbox(
    State(kernel): State<Kernel>,
    Path((session_id, inbox_id)): Path<(SessionId, MessageId)>,
    body: Result<Json<InboxUpdateRequest>, JsonRejection>,
) -> Result<StatusCode, ApiError> {
    let request = parse_json(body)?;
    kernel
        .update_inbox(session_id, inbox_id, request.delivery)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /api/session/{session_id}/command`：执行斜杠命令。
pub async fn run_command(
    State(kernel): State<Kernel>,
    Path(session_id): Path<SessionId>,
    body: Result<Json<CommandRequest>, JsonRejection>,
) -> Result<StatusCode, ApiError> {
    let request = parse_json(body)?;
    kernel.run_command(session_id, request).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /api/session/{session_id}/interrupt`：取消进行中的回合。
pub async fn interrupt(
    State(kernel): State<Kernel>,
    Path(session_id): Path<SessionId>,
) -> Result<StatusCode, ApiError> {
    kernel.cancel_turn(session_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `GET /api/event`：订阅内核事件流。
pub async fn events(State(kernel): State<Kernel>) -> Response {
    sse::event_response(kernel.subscribe())
}

/// `GET /api/experimental/session/{session_id}/log`：回放并可跟随 durable 日志。
pub async fn session_log(
    State(kernel): State<Kernel>,
    Path(session_id): Path<SessionId>,
    query: Result<Query<LogQuery>, QueryRejection>,
) -> Result<Response, ApiError> {
    let query = parse_query(query)?;
    if !query.follow {
        let entries = kernel.session_log(session_id, query.after).await?;
        return Ok(sse::session_log_replay(entries));
    }
    let receiver = kernel.subscribe_log();
    let entries = kernel.session_log(session_id.clone(), query.after).await?;
    let max_seq = entries
        .iter()
        .map(|entry| entry.seq)
        .max()
        .unwrap_or(query.after);
    let replay = stream::iter(
        entries
            .into_iter()
            .map(|entry| sse::log_frame(&entry)),
    );
    let live = stream::unfold(
        (receiver, session_id, max_seq),
        |(mut receiver, session_id, max_seq)| async move {
            loop {
                match receiver.recv().await {
                    Ok(event) => {
                        let matches = event.session_id == session_id
                            && event.entry.seq > max_seq;
                        if matches {
                            let next_seq = event.entry.seq;
                            let frame = sse::log_frame(&event.entry);
                            return Some((frame, (receiver, session_id, next_seq)));
                        }
                    }
                    Err(RecvError::Lagged(_)) => continue,
                    Err(RecvError::Closed) => return None,
                }
            }
        },
    );
    Ok(sse::stream_response(replay.chain(live)))
}
