// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 可选的访问密码与配对会话认证（对应 `packages/server/src/auth.ts` 与
//! `middleware/authorization.ts`）。
//!
//! 密码启用后，除配对兑换路径外所有请求都要带 Basic 凭据、`auth_token`
//! 查询参数或同源会话 cookie；会话 token 使用由密码派生的 HMAC-SHA256 签名，
//! 轮换密码会同时让旧会话失效。

use std::time::{SystemTime, UNIX_EPOCH};

use axum::extract::{Request, State};
use axum::http::header::{
    AUTHORIZATION, COOKIE, WWW_AUTHENTICATE,
};
use axum::http::{HeaderMap, HeaderValue, Uri};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use base64::Engine;
use base64::engine::general_purpose::{
    STANDARD, STANDARD_NO_PAD, URL_SAFE, URL_SAFE_NO_PAD,
};
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;

use crate::error::ApiError;

type HmacSha256 = Hmac<Sha256>;

/// 配对会话 token 有效期（秒）。
pub(crate) const SESSION_TTL_SECONDS: u64 = 30 * 24 * 60 * 60;
/// 未认证响应的固定消息。
pub(crate) const UNAUTHORIZED_MESSAGE: &str = "Authentication required";

const USERNAME: &str = "vulkara";
const WWW_AUTHENTICATE_VALUE: &str = "Basic realm=\"Secure Area\"";

/// 服务端访问认证配置。
#[derive(Clone, Debug, Default)]
pub(crate) struct AuthConfig {
    password: Option<String>,
}

impl AuthConfig {
    pub(crate) fn new(password: Option<String>) -> Self {
        Self {
            password: password.filter(|value| !value.is_empty()),
        }
    }

    /// 是否启用了访问密码；空密码视同未配置。
    pub(crate) fn required(&self) -> bool {
        self.password.is_some()
    }

    /// 用户名必须是 `vulkara`，密码既可以是配置密码，也可以是配对会话 token。
    fn authorized(&self, username: &str, password: &str) -> bool {
        let Some(expected) = &self.password else {
            return false;
        };
        username == USERNAME
            && (constant_time_eq(password.as_bytes(), expected.as_bytes())
                || self.verify_session(password))
    }

    /// 为通过配对码兑换的客户端签发会话 token。
    pub(crate) fn issue_session(&self) -> Option<String> {
        let password = self.password.as_ref()?;
        let expires = now_millis() / 1000 + SESSION_TTL_SECONDS;
        let expires = expires.to_string();
        Some(format!("{expires}.{}", sign(password, &expires)))
    }

    fn verify_session(&self, token: &str) -> bool {
        let Some(password) = &self.password else {
            return false;
        };
        let Some((expires, signature)) = token.split_once('.') else {
            return false;
        };
        if signature.contains('.') {
            return false;
        }
        let Ok(seconds) = expires.parse::<u64>() else {
            return false;
        };
        if seconds > 9_007_199_254_740_991
            || seconds.saturating_mul(1000) <= now_millis()
        {
            return false;
        }
        let expected = sign(password, expires);
        constant_time_eq(signature.as_bytes(), expected.as_bytes())
    }

    fn authorized_request(&self, headers: &HeaderMap, uri: &Uri) -> bool {
        let token = uri.query().and_then(|query| {
            crate::location::query_values(Some(query), "auth_token")
                .into_iter()
                .next()
        });
        let credential = match token.filter(|value| !value.is_empty()) {
            Some(token) => decode_credential(&token),
            None => headers
                .get(AUTHORIZATION)
                .and_then(|value| value.to_str().ok())
                .and_then(parse_basic)
                .unwrap_or_default(),
        };
        if self.authorized(&credential.0, &credential.1) {
            return true;
        }
        self.authorized_by_cookie(headers)
    }

    fn authorized_by_cookie(&self, headers: &HeaderMap) -> bool {
        let name = session_cookie_name(header_str(headers, "host"));
        let token = headers
            .get_all(COOKIE)
            .iter()
            .filter_map(|value| value.to_str().ok())
            .flat_map(|value| value.split(';'))
            .filter_map(|part| part.trim().split_once('='))
            .find_map(|(key, value)| (key == name).then_some(value));
        let Some(token) = token else {
            return false;
        };
        if let Some(origin) = header_str(headers, "origin") {
            let host = header_str(headers, "host").unwrap_or("");
            if !crate::cors::same_host(origin, host) {
                return false;
            }
        }
        self.verify_session(token)
    }
}

/// Axum 中间件：配置了密码时校验每个请求，配对兑换路径除外。
pub(crate) async fn authorize(
    State(auth): State<AuthConfig>,
    request: Request,
    next: Next,
) -> Response {
    if !auth.required() || is_pairing_connect_path(request.uri().path()) {
        return next.run(request).await;
    }
    if auth.authorized_request(request.headers(), request.uri()) {
        return next.run(request).await;
    }
    unauthorized_response(request.headers())
}

/// 未认证响应；非浏览器客户端与页面导航附带 Basic 挑战头。
pub(crate) fn unauthorized_response(headers: &HeaderMap) -> Response {
    let mut response =
        ApiError::unauthorized(UNAUTHORIZED_MESSAGE).into_response();
    if challenge_request(headers) {
        response.headers_mut().insert(
            WWW_AUTHENTICATE,
            HeaderValue::from_static(WWW_AUTHENTICATE_VALUE),
        );
    }
    response
}

/// 配对兑换路径 `/auth/connect/:code`，不经过常规鉴权。
fn is_pairing_connect_path(path: &str) -> bool {
    let Some(code) = path.strip_prefix("/auth/connect/") else {
        return false;
    };
    !code.is_empty() && !code.contains('/')
}

/// 浏览器原生 Basic 弹窗会卡住 Web 应用自身的登录界面，只挑战非浏览器
/// 客户端与页面导航。
fn challenge_request(headers: &HeaderMap) -> bool {
    match header_str(headers, "sec-fetch-mode") {
        None => true,
        Some(mode) => mode == "navigate",
    }
}

/// 浏览器同主机共享 cookie，cookie 名带端口避免同机多个服务互相覆盖。
pub(crate) fn session_cookie_name(host: Option<&str>) -> String {
    let port = host
        .and_then(host_port)
        .filter(|port| *port != "80");
    match port {
        Some(port) => format!("vulkara_session_{port}"),
        None => "vulkara_session".to_owned(),
    }
}

fn host_port(host: &str) -> Option<&str> {
    if let Some(rest) = host.strip_prefix('[') {
        let (_, after) = rest.split_once(']')?;
        return after.strip_prefix(':').filter(|port| !port.is_empty());
    }
    let (_, port) = host.rsplit_once(':')?;
    (!port.is_empty() && port.bytes().all(|byte| byte.is_ascii_digit()))
        .then_some(port)
}

fn header_str<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers
        .get(name)
        .and_then(|value| value.to_str().ok())
}

fn parse_basic(header: &str) -> Option<(String, String)> {
    let (scheme, value) = header.split_once(char::is_whitespace)?;
    if !scheme.eq_ignore_ascii_case("basic") {
        return None;
    }
    let value = value.trim_start();
    if value.is_empty() {
        return None;
    }
    Some(decode_credential(value))
}

fn decode_credential(encoded: &str) -> (String, String) {
    let Some(decoded) = decode_base64(encoded) else {
        return (String::new(), String::new());
    };
    let Some((username, password)) = decoded.split_once(':') else {
        return (String::new(), String::new());
    };
    (username.to_owned(), password.to_owned())
}

fn decode_base64(input: &str) -> Option<String> {
    let bytes = [
        STANDARD,
        STANDARD_NO_PAD,
        URL_SAFE,
        URL_SAFE_NO_PAD,
    ]
    .into_iter()
    .find_map(|engine| engine.decode(input).ok())?;
    String::from_utf8(bytes).ok()
}

fn sign(password: &str, payload: &str) -> String {
    let mut derive =
        HmacSha256::new_from_slice(password.as_bytes()).expect("HMAC accepts any key length");
    derive.update(b"vulkara-session-v1");
    let key = derive.finalize().into_bytes();
    let mut mac =
        HmacSha256::new_from_slice(&key).expect("HMAC accepts any key length");
    mac.update(payload.as_bytes());
    URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes())
}

fn constant_time_eq(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let mut diff = 0u8;
    for (left, right) in left.iter().zip(right) {
        diff |= left ^ right;
    }
    diff == 0
}

fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}
