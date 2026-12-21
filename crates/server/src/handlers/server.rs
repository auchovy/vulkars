// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 服务端自身端点：信息查询、配对码签发与配对兑换。

use axum::Json;
use axum::extract::{Extension, Path};
use axum::http::header::{ACCEPT, HOST, LOCATION, SET_COOKIE};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use protocol::server::{PairingCode, PairingSession, ServerInfo};

use crate::auth::{self, AuthConfig, SESSION_TTL_SECONDS};
use crate::error::ApiError;
use crate::pairing::PairingStore;

/// `GET /api/info`：返回服务端元信息。
pub async fn info(Extension(info): Extension<ServerInfo>) -> Json<ServerInfo> {
    Json(info)
}

/// `POST /api/pair`：签发短期一次性配对码。
pub async fn pair(
    Extension(pairing): Extension<PairingStore>,
) -> Result<Json<PairingCode>, ApiError> {
    pairing.issue().map(Json).map_err(ApiError::internal)
}

/// `GET /auth/connect/{code}`：浏览器写入会话 cookie 并跳转，API 客户端拿到 token。
pub async fn connect(
    Extension(pairing): Extension<PairingStore>,
    Extension(auth): Extension<AuthConfig>,
    Path(code): Path<String>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let browser = headers
        .get(ACCEPT)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.contains("text/html"));
    let token = if pairing.consume(&code) {
        auth.issue_session()
    } else {
        None
    };
    let Some(token) = token else {
        if !browser {
            return Err(ApiError::unauthorized(
                "Pairing link expired or already used",
            ));
        }
        return Ok((
            StatusCode::UNAUTHORIZED,
            "This pairing link expired or was already used. Run `vulkara pair` to get a new one.",
        )
            .into_response());
    };
    if !browser {
        return Ok(Json(PairingSession { token }).into_response());
    }
    let name = auth::session_cookie_name(
        headers.get(HOST).and_then(|value| value.to_str().ok()),
    );
    let cookie = format!(
        "{name}={token}; Path=/; HttpOnly; SameSite=Lax; Max-Age={SESSION_TTL_SECONDS}"
    );
    let cookie = HeaderValue::from_str(&cookie)
        .map_err(|error| ApiError::internal(error.to_string()))?;
    let mut response = StatusCode::FOUND.into_response();
    let headers = response.headers_mut();
    headers.insert(LOCATION, HeaderValue::from_static("/"));
    headers.insert(SET_COOKIE, cookie);
    Ok(response)
}
