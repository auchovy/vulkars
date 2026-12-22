// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! provider 目录；供应商协议适配与网络请求由 `ai` crate 提供。

use std::collections::BTreeMap;

use protocol::model::ProviderId;

use crate::config::{KernelConfig, ProviderConfig};

mod catalog;

pub(crate) use ai::{merge_compatibility, merge_headers, merge_overlay, model_settings};
pub(crate) use catalog::ProviderCatalog;

/// 旧版启动配置里的 provider 密钥；只在解析运行时凭据时使用。
pub(crate) fn legacy_api_keys(config: &KernelConfig) -> BTreeMap<ProviderId, String> {
    config
        .providers
        .iter()
        .filter_map(|provider: &ProviderConfig| {
            provider
                .api_key
                .clone()
                .filter(|key| !key.is_empty())
                .map(|key| (provider.id.clone(), key))
        })
        .collect()
}
