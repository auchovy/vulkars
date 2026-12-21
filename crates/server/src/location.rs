// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 请求位置上下文：目录解析、查询参数解码与 `LocationResponse` 包装。

use std::path::{Path, PathBuf};

use axum::http::HeaderMap;
use protocol::id::ProjectId;
use protocol::location::{LocationInfo, LocationProject, LocationResponse};

/// 从查询 `location[directory]`、请求头 `x-vulkara-directory` 或进程当前目录
/// 解析请求目录；请求头里的值按 `decodeURIComponent` 语义解码。
pub(crate) fn request_directory(headers: &HeaderMap, raw_query: Option<&str>) -> PathBuf {
    if let Some(directory) = query_values(raw_query, "location[directory]")
        .into_iter()
        .find(|value| !value.is_empty())
    {
        return PathBuf::from(directory);
    }
    if let Some(raw) = headers
        .get("x-vulkara-directory")
        .and_then(|value| value.to_str().ok())
        .filter(|value| !value.is_empty())
    {
        return PathBuf::from(decode_component(raw, false));
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

/// 解析原始查询串中某个键的全部取值（支持重复键）。
pub(crate) fn query_values(raw: Option<&str>, key: &str) -> Vec<String> {
    let Some(raw) = raw else {
        return Vec::new();
    };
    raw.split('&')
        .filter(|pair| !pair.is_empty())
        .filter_map(|pair| {
            let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
            let name = decode_component(name, true);
            if name != key {
                return None;
            }
            Some(decode_component(value, true))
        })
        .collect()
}

/// 构造带位置信息的响应；当前先把请求目录映射到本地项目。
pub(crate) fn response<T>(directory: PathBuf, data: T) -> LocationResponse<T> {
    let absolute = if directory.is_absolute() {
        directory
    } else {
        std::env::current_dir()
            .map(|cwd| cwd.join(&directory))
            .unwrap_or(directory)
    };
    let directory_text = absolute.to_string_lossy().into_owned();
    let canonical = std::fs::canonicalize(&absolute)
        .unwrap_or_else(|_| absolute.clone())
        .to_string_lossy()
        .into_owned();
    let location = LocationInfo {
        directory: directory_text.clone(),
        workspace_id: None,
        project: LocationProject {
            id: ProjectId::new("prj_local"),
            directory: directory_text,
            canonical,
        },
    };
    LocationResponse { location, data }
}

/// 解码 URI 组件；遇到非法转义或非法 UTF-8 时退回原值。
fn decode_component(input: &str, plus_as_space: bool) -> String {
    let bytes = input.as_bytes();
    let mut output = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'+' if plus_as_space => {
                output.push(b' ');
                index += 1;
            }
            b'%' => {
                if index + 2 >= bytes.len() {
                    return input.to_owned();
                }
                let high = hex(bytes[index + 1]);
                let low = hex(bytes[index + 2]);
                let (Some(high), Some(low)) = (high, low) else {
                    return input.to_owned();
                };
                output.push((high << 4) | low);
                index += 3;
            }
            byte => {
                output.push(byte);
                index += 1;
            }
        }
    }
    match String::from_utf8(output) {
        Ok(decoded) => decoded,
        Err(_) => input.to_owned(),
    }
}

fn hex(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

#[allow(dead_code)]
fn _path(_: &Path) {}
