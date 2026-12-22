// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 供应商调用失败的标准协议：推理流与模型探测共用同一套失败类型与分类。
use std::fmt;

/// provider 失败的分类，供重试策略与错误映射判断。
#[derive(Clone, Debug)]
pub enum ProviderFailureKind {
    /// 上游返回了非 2xx 状态。
    Status {
        status: u16,
        retry_after_ms: Option<u64>,
        should_retry: Option<bool>,
    },
    /// 网络或传输层失败。
    Transport { timeout: bool, not_sent: bool },
    /// 上游响应无法解析（流分块损坏等）。
    Protocol,
}

/// 一次 provider 调用失败的详情。
#[derive(Clone, Debug)]
pub struct ProviderFailure {
    pub message: String,
    pub kind: ProviderFailureKind,
}

impl ProviderFailure {
    /// 上游返回非 2xx 状态。
    pub fn status(
        status: u16,
        retry_after_ms: Option<u64>,
        should_retry: Option<bool>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            message: message.into(),
            kind: ProviderFailureKind::Status {
                status,
                retry_after_ms,
                should_retry,
            },
        }
    }

    /// 网络或传输层失败。
    pub fn transport(timeout: bool, not_sent: bool, message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            kind: ProviderFailureKind::Transport { timeout, not_sent },
        }
    }

    /// 上游响应或流分块无法解析。
    pub fn protocol(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            kind: ProviderFailureKind::Protocol,
        }
    }
}

impl fmt::Display for ProviderFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ProviderFailure {}

/// 流接收方已关闭时的内部中止错误；调用方已不再消费，不会有外部可见结果。
pub(crate) fn closed() -> ProviderFailure {
    ProviderFailure::protocol("provider stream closed")
}
