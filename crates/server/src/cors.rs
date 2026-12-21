// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! CORS 策略与中间件（对应 `packages/server/src/cors.ts` 与 `process.ts`）。

use axum::extract::{Request, State};
use axum::http::header::{
    ACCESS_CONTROL_ALLOW_HEADERS, ACCESS_CONTROL_ALLOW_METHODS,
    ACCESS_CONTROL_ALLOW_ORIGIN, ACCESS_CONTROL_MAX_AGE,
    ACCESS_CONTROL_REQUEST_HEADERS, ORIGIN, VARY,
};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

const ALLOWED_METHODS: &str = "GET, HEAD, PUT, PATCH, POST, DELETE";
const MAX_AGE: &str = "86400";

/// 允许的额外来源（对应 TS `ServerOptions.cors`）。
#[derive(Clone, Debug, Default)]
pub(crate) struct CorsOptions {
    allowed: Vec<String>,
}

impl CorsOptions {
    pub(crate) fn new(allowed: Vec<String>) -> Self {
        Self { allowed }
    }

    fn allows_origin(&self, origin: &str) -> bool {
        is_allowed_cors_origin(Some(origin), &self.allowed)
    }
}

/// 是否允许跨域来源；缺省来源视为允许（同源或非浏览器请求）。
pub(crate) fn is_allowed_cors_origin(
    input: Option<&str>,
    extra: &[String],
) -> bool {
    let Some(input) = input.filter(|value| !value.is_empty()) else {
        return true;
    };
    if input.starts_with("http://localhost:") {
        return true;
    }
    if input.starts_with("http://127.0.0.1:") {
        return true;
    }
    if input.starts_with("oc://renderer") {
        return true;
    }
    if matches!(
        input,
        "tauri://localhost"
            | "http://tauri.localhost"
            | "https://tauri.localhost"
    ) {
        return true;
    }
    if is_vulkara_origin(input) {
        return true;
    }
    extra.iter().any(|origin| origin == input)
}

fn is_vulkara_origin(input: &str) -> bool {
    let Some(host) = input.strip_prefix("https://") else {
        return false;
    };
    let Some(prefix) = host.strip_suffix("vulkara.ai") else {
        return false;
    };
    if prefix.is_empty() {
        return true;
    }
    let Some(prefix) = prefix.strip_suffix('.') else {
        return false;
    };
    !prefix.is_empty()
        && prefix.split('.').all(|label| {
            !label.is_empty()
                && label.bytes().all(|byte| {
                    byte.is_ascii_lowercase()
                        || byte.is_ascii_digit()
                        || byte == b'-'
                })
        })
}

/// 请求来源的 authority 是否与 Host 一致（忽略大小写）。
pub(crate) fn same_host(origin: &str, host: &str) -> bool {
    let Some((_, rest)) = origin.split_once("://") else {
        return false;
    };
    let authority = rest.split('/').next().unwrap_or("");
    authority.eq_ignore_ascii_case(host)
}

/// Axum 中间件：按 `allowedOrigins` 规则添加 CORS 头并响应预检请求。
pub(crate) async fn apply(
    State(cors): State<CorsOptions>,
    request: Request,
    next: Next,
) -> Response {
    let origin = request
        .headers()
        .get(ORIGIN)
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    if request.method() == Method::OPTIONS {
        let mut response = StatusCode::NO_CONTENT.into_response();
        let headers = response.headers_mut();
        headers.insert(
            ACCESS_CONTROL_ALLOW_METHODS,
            HeaderValue::from_static(ALLOWED_METHODS),
        );
        headers.insert(
            ACCESS_CONTROL_MAX_AGE,
            HeaderValue::from_static(MAX_AGE),
        );
        if let Some(origin) = origin.as_deref() {
            headers.append(VARY, HeaderValue::from_static("Origin"));
            if cors.allows_origin(origin) {
                if let Ok(value) = HeaderValue::from_str(origin) {
                    headers.insert(ACCESS_CONTROL_ALLOW_ORIGIN, value);
                }
            }
        }
        insert_request_headers(headers, request.headers());
        return response;
    }
    let mut response = next.run(request).await;
    if let Some(origin) = origin {
        let headers = response.headers_mut();
        headers.append(VARY, HeaderValue::from_static("Origin"));
        if cors.allows_origin(&origin) {
            if let Ok(value) = HeaderValue::from_str(&origin) {
                headers.insert(ACCESS_CONTROL_ALLOW_ORIGIN, value);
            }
        }
    }
    response
}

fn insert_request_headers(
    headers: &mut axum::http::HeaderMap,
    request_headers: &HeaderMap,
) {
    let Some(requested) = request_headers.get(ACCESS_CONTROL_REQUEST_HEADERS)
    else {
        return;
    };
    headers.insert(ACCESS_CONTROL_ALLOW_HEADERS, requested.clone());
    headers.append(
        VARY,
        HeaderValue::from_static("Access-Control-Request-Headers"),
    );
}
