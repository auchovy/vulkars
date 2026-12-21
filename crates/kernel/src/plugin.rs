// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 插件服务：把 `vkx` 的包管理、本地发现、注册表与 inbox 语义接到内核存储和事件总线上。
//!
//! 同步的本地读写命令直接执行；下载与注册表访问在内核里用 `tokio::spawn` 发起，
//! 保证内核仍是唯一的外部调用边界。当前阶段不执行插件代码，安装与卸载只影响文件与事件。

use std::path::PathBuf;
use std::sync::Arc;

use protocol::event::Event;
use protocol::id::PluginId;
use protocol::plugin::{
    GuiBundle, InboxPublish, InboxPublishResponse, InboxRecord, PluginBundleRequest,
    PluginCheckRequest, PluginInfo, PluginInstallResponse, PluginLocalEntry, PluginReadmeResponse,
    PluginSource, PluginUninstallResponse,
};
use vkx::inbox::KvStore;
use vkx::{VkxError, bundle, download, inbox, installed, local, paths, registry};

use crate::bus::EventBus;
use crate::config::{KernelConfig, global_directory};
use crate::error::KernelError;
use crate::store::SessionStore;

pub(crate) struct PluginService {
    home: PathBuf,
    config_dir: PathBuf,
    store: Arc<dyn SessionStore>,
    bus: EventBus,
    app_version: String,
}

impl PluginService {
    pub(crate) fn new(
        config: &KernelConfig,
        store: Arc<dyn SessionStore>,
        bus: EventBus,
    ) -> Self {
        let home = paths::resolve_home(config.home_directory.as_deref());
        let config_dir = config
            .config_global_directory
            .clone()
            .unwrap_or_else(global_directory);
        // 上一次中断的安装会留下 staging 目录，旧版本也可能留下宿主模块链接；启动时清理。
        let _ = bundle::reconcile_installed(&home);
        Self {
            home,
            config_dir,
            store,
            bus,
            app_version: env!("CARGO_PKG_VERSION").to_owned(),
        }
    }

    fn kv(&self) -> KvView<'_> {
        KvView(self.store.as_ref())
    }

    pub(crate) fn list(&self) -> Result<Vec<PluginInfo>, KernelError> {
        Ok(installed::list(&self.home))
    }

    pub(crate) fn gui(&self, id: &PluginId) -> Result<GuiBundle, KernelError> {
        installed::gui_bundle(&self.home, id.as_str()).ok_or_else(|| {
            KernelError::PluginNotFound {
                plugin_id: id.to_string(),
                message: format!(
                    "No active plugin with a ./gui-experimental bundle: {id}"
                ),
            }
        })
    }

    pub(crate) fn check(
        &self,
        request: PluginCheckRequest,
    ) -> Result<Vec<PluginInfo>, KernelError> {
        let inventory = self.list()?;
        let targets: Vec<&str> = inventory
            .iter()
            .filter_map(|plugin| match &plugin.source {
                PluginSource::Package { target, .. } => Some(target.as_str()),
                _ => None,
            })
            .collect();
        if let Some(target) = request.target.as_deref() {
            if !targets.contains(&target) {
                return Err(KernelError::InvalidRequest(format!(
                    "Plugin package is not in the current server inventory: {target}"
                )));
            }
        }
        Ok(inventory)
    }

    pub(crate) fn update(&self, targets: Vec<String>) -> Result<(), KernelError> {
        let inventory = self.list()?;
        let unknown: Vec<&str> = targets
            .iter()
            .filter(|target| {
                !inventory.iter().any(|plugin| {
                    matches!(
                        &plugin.source,
                        PluginSource::Package { target: known, .. } if known == *target
                    )
                })
            })
            .map(String::as_str)
            .collect();
        if !unknown.is_empty() {
            return Err(KernelError::InvalidRequest(format!(
                "Plugin packages are not in the current server inventory: {}",
                unknown.join(", ")
            )));
        }
        Ok(())
    }

    pub(crate) fn local_plugins(
        &self,
    ) -> Result<Vec<PluginLocalEntry>, KernelError> {
        Ok(local::list(&self.home))
    }

    pub(crate) async fn catalog(
        &self,
    ) -> Result<Vec<PluginLocalEntry>, KernelError> {
        let local = local::list(&self.home);
        // 注册表不可用或未配置时不能拖垮本机目录。
        let published = registry::catalog().await.unwrap_or_default();
        Ok(registry::merge(local, published))
    }

    pub(crate) async fn readme(
        &self,
        id: &PluginId,
        version: Option<&str>,
    ) -> Result<PluginReadmeResponse, KernelError> {
        match registry::readme(id.as_str(), version).await {
            Ok(details) => Ok(PluginReadmeResponse { details }),
            Err(error) => Err(KernelError::PluginNotFound {
                plugin_id: id.to_string(),
                message: error.to_string(),
            }),
        }
    }

    pub(crate) async fn install(
        &self,
        request: PluginBundleRequest,
    ) -> Result<PluginInstallResponse, KernelError> {
        let staged = match &request.bundle {
            Some(source) => Some(
                download::download(source)
                    .await
                    .map_err(|error| KernelError::InvalidRequest(error.to_string()))?,
            ),
            None => None,
        };
        let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        let installed = bundle::install(bundle::InstallInput {
            id: request.id.as_str(),
            version: request.version.as_deref(),
            config: &self.config_dir,
            cwd: &cwd,
            home: &self.home,
            vulkara_version: Some(&self.app_version),
            file: staged.as_ref().map(|bundle| bundle.file()),
            replace: false,
        })
        .map_err(|error| KernelError::InvalidRequest(error.to_string()))?;
        drop(staged);
        self.bus.publish(Event::PluginUpdated {});
        Ok(PluginInstallResponse {
            id: request.id,
            version: installed.version,
            path: installed.path.to_string_lossy().into_owned(),
        })
    }

    pub(crate) fn uninstall(
        &self,
        id: &PluginId,
    ) -> Result<PluginUninstallResponse, KernelError> {
        let uninstalled = bundle::uninstall(id.as_str(), &self.home, &self.config_dir)
            .map_err(invalid_request)?;
        self.bus.publish(Event::PluginUpdated {});
        Ok(PluginUninstallResponse {
            id: id.clone(),
            removed: uninstalled.removed,
        })
    }

    pub(crate) fn reload(
        &self,
        id: &PluginId,
    ) -> Result<protocol::plugin::PluginIdResponse, KernelError> {
        let inventory = self.list()?;
        if !inventory
            .iter()
            .any(|plugin| plugin.id.as_ref() == Some(id))
        {
            return Err(KernelError::PluginNotFound {
                plugin_id: id.to_string(),
                message: format!(
                    "Plugin is not in the current server inventory: {id}"
                ),
            });
        }
        self.bus.publish(Event::PluginUpdated {});
        Ok(protocol::plugin::PluginIdResponse { id: id.clone() })
    }

    pub(crate) fn runtime_retry(
        &self,
        id: &PluginId,
    ) -> Result<protocol::plugin::PluginIdResponse, KernelError> {
        let inventory = self.list()?;
        let has_runtime = inventory.iter().any(|plugin| {
            plugin.id.as_ref() == Some(id) && plugin.runtime.is_some()
        });
        if !has_runtime {
            return Err(KernelError::PluginNotFound {
                plugin_id: id.to_string(),
                message: format!(
                    "Plugin is not in the current server inventory with a runtime: {id}"
                ),
            });
        }
        self.bus.publish(Event::PluginUpdated {});
        Ok(protocol::plugin::PluginIdResponse { id: id.clone() })
    }

    pub(crate) fn inbox_list(&self) -> Result<Vec<InboxRecord>, KernelError> {
        inbox::list(&self.kv()).map_err(vkx_to_kernel)
    }

    pub(crate) fn inbox_publish(
        &self,
        payload: InboxPublish,
    ) -> Result<InboxPublishResponse, KernelError> {
        let id = inbox::publish(
            &self.kv(),
            payload.plugin.as_str(),
            &payload.message,
        )
        .map_err(vkx_to_kernel)?;
        Ok(InboxPublishResponse { id })
    }

    pub(crate) fn inbox_mark(&self, id: &str) -> Result<(), KernelError> {
        inbox::mark(&self.kv(), id).map_err(vkx_to_kernel)
    }

    pub(crate) fn inbox_delete(&self, id: &str) -> Result<(), KernelError> {
        inbox::remove(&self.kv(), id).map_err(vkx_to_kernel)
    }
}

fn invalid_request(error: VkxError) -> KernelError {
    KernelError::InvalidRequest(error.to_string())
}

fn vkx_to_kernel(error: VkxError) -> KernelError {
    match error {
        VkxError::Invalid(message) => KernelError::InvalidRequest(message),
        VkxError::PluginNotFound(message) => KernelError::PluginNotFound {
            plugin_id: String::new(),
            message,
        },
        VkxError::ServiceUnavailable(message) => {
            KernelError::ServiceUnavailable(message)
        }
        VkxError::Storage(message) => KernelError::Storage(message),
    }
}

/// 把内核 KV 存储适配成 `vkx::inbox` 需要的接口。
struct KvView<'a>(&'a dyn SessionStore);

fn kv_error(error: KernelError) -> VkxError {
    match error {
        KernelError::Storage(message) => VkxError::Storage(message),
        other => VkxError::Storage(other.to_string()),
    }
}

impl KvStore for KvView<'_> {
    fn get(&self, key: &str) -> Result<Option<String>, VkxError> {
        self.0.kv_get(key).map_err(kv_error)
    }

    fn set(&self, key: &str, value: &str) -> Result<(), VkxError> {
        self.0.kv_set(key, value).map_err(kv_error)
    }

    fn delete(&self, key: &str) -> Result<bool, VkxError> {
        self.0.kv_delete(key).map_err(kv_error)
    }

    fn scan(&self, prefix: &str) -> Result<Vec<(String, String)>, VkxError> {
        self.0.kv_scan(prefix).map_err(kv_error)
    }
}
