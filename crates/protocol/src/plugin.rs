// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 统一 vkx 插件类型（对应 TS `packages/schema/src/plugin.ts`、`plugin-manifest.ts`、
//! `packages/vkx/src/configuration.ts` 与 `packages/protocol/src/groups/plugin.ts`）。
//!
//! 这里是插件数据的唯一来源：协议、内核插件服务、服务端路由、客户端与界面都复用这些类型，
//! 不再各自维护一套插件模型。

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::id::PluginId;

/// 客户端提供的插件与技能目录分类。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Category {
    Automation,
    Productivity,
    Design,
    DeveloperTools,
    Data,
}

impl Category {
    pub const ALL: [Category; 5] = [
        Category::Automation,
        Category::Productivity,
        Category::Design,
        Category::DeveloperTools,
        Category::Data,
    ];

    /// 线协议里的分类标识。
    pub fn id(self) -> &'static str {
        match self {
            Self::Automation => "automation",
            Self::Productivity => "productivity",
            Self::Design => "design",
            Self::DeveloperTools => "developer-tools",
            Self::Data => "data",
        }
    }

    /// 解析分类标识；未知分类返回 `None`。
    pub fn from_id(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|category| category.id() == value)
    }
}

/// 插件的来源。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum PluginSource {
    Builtin,
    Package {
        target: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        version: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        outdated: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        updating: Option<bool>,
    },
    Local {
        path: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        version: Option<String>,
    },
    Sdk,
}

impl PluginSource {
    /// 线协议里的来源类型标识。
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Builtin => "builtin",
            Self::Package { .. } => "package",
            Self::Local { .. } => "local",
            Self::Sdk => "sdk",
        }
    }

    /// 本地安装目录在清单里声明的版本。
    pub fn local_version(&self) -> Option<&str> {
        match self {
            Self::Local { version, .. } => version.as_deref(),
            _ => None,
        }
    }
}

/// 插件声明的运行部件。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginFeatures {
    #[serde(default, skip_serializing_if = "is_false")]
    pub server: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub tui: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub rpc: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub gui: bool,
}

impl PluginFeatures {
    pub fn server() -> Self {
        Self {
            server: true,
            ..Self::default()
        }
    }
}

fn is_false(value: &bool) -> bool {
    !*value
}

/// 插件预构建的 CommonJS GUI bundle（`./gui-experimental`）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GuiBundle {
    pub code: String,
    pub revision: String,
    pub options: BTreeMap<String, Value>,
}

/// 插件未运行的结构化原因，客户端负责本地化展示。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Reason {
    TransformFailed { state: String },
    ActivationTimeout { seconds: f64 },
    LoadTimeout { seconds: f64 },
    LoadFailed,
}

/// 插件当前状态。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "lowercase")]
pub enum PluginState {
    Active,
    Failed {
        error: String,
        #[serde(rename = "ref", default, skip_serializing_if = "Option::is_none")]
        reference: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<Reason>,
    },
}

impl PluginState {
    pub fn is_active(&self) -> bool {
        matches!(self, Self::Active)
    }
}

/// 插件在浏览器里展示的技能摘要。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillBrief {
    pub id: String,
    pub name: String,
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
}

/// 插件在应用浏览器里展示的卡片信息。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PluginDisplay {
    pub name: String,
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repository: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<Category>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skills: Option<Vec<SkillBrief>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tools: Option<Vec<String>>,
}

/// 插件隔离运行环境的准备状态。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RuntimeStatus {
    Ready,
    Preparing,
    Failed,
}

/// 准备运行环境的当前阶段。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RuntimePhase {
    Runtime,
    Dependencies,
}

/// 插件隔离运行环境的准备结果。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginRuntime {
    pub status: RuntimeStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phase: Option<RuntimePhase>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(rename = "ref", default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<String>,
}

/// 已发现或已安装插件的完整描述（`GET /api/plugin` 条目）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PluginInfo {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<PluginId>,
    pub source: PluginSource,
    pub features: PluginFeatures,
    pub state: PluginState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display: Option<PluginDisplay>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub details: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runtime: Option<PluginRuntime>,
}

/// 本地发现目录里一个可安装的插件版本。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginLocalVersion {
    pub version: String,
    /// 版本目录内的 `.vkx` 文件名。
    pub file: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
}

/// 本地发现目录里的一个插件及其可用版本（版本按新到旧排列）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PluginLocalEntry {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display: Option<PluginDisplay>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub details: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runtime: Option<ManifestRuntime>,
    pub versions: Vec<PluginLocalVersion>,
}

/// 插件可提供的四个部件。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PluginKind {
    Server,
    Gui,
    Tui,
    Rpc,
}

impl PluginKind {
    pub const ALL: [PluginKind; 4] = [
        PluginKind::Server,
        PluginKind::Gui,
        PluginKind::Tui,
        PluginKind::Rpc,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::Server => "server",
            Self::Gui => "gui",
            Self::Tui => "tui",
            Self::Rpc => "rpc",
        }
    }

    /// 宿主按顺序尝试的入口扩展名。
    pub fn extensions(self) -> &'static [&'static str] {
        match self {
            Self::Gui => &[".js", ".cjs"],
            Self::Server | Self::Tui | Self::Rpc => &[".ts", ".tsx", ".js", ".mjs"],
        }
    }
}

/// 清单里的入口声明：每个部件一个相对路径、无扩展名、以 `/main` 结尾。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestEntry {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gui: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tui: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rpc: Option<String>,
}

impl ManifestEntry {
    pub fn get(&self, kind: PluginKind) -> Option<&str> {
        match kind {
            PluginKind::Server => self.server.as_deref(),
            PluginKind::Gui => self.gui.as_deref(),
            PluginKind::Tui => self.tui.as_deref(),
            PluginKind::Rpc => self.rpc.as_deref(),
        }
    }

    pub fn set(&mut self, kind: PluginKind, value: String) {
        match kind {
            PluginKind::Server => self.server = Some(value),
            PluginKind::Gui => self.gui = Some(value),
            PluginKind::Tui => self.tui = Some(value),
            PluginKind::Rpc => self.rpc = Some(value),
        }
    }
}

/// 清单声明的解释器与依赖要求。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestRuntime {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub python: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dependencies: Option<Vec<String>>,
}

/// 清单声明的一项技能。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestSkill {
    pub id: String,
    pub name: String,
    pub description: String,
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
}

/// 清单声明的插件卡片信息。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ManifestDisplay {
    pub name: String,
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repository: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<Category>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tools: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
}

/// 清单声明的校验和条目。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestFile {
    pub path: String,
    pub sha256: String,
}

/// 清单声明的最低 Vulkara 版本要求。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestRequires {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vulkara: Option<String>,
}

/// 扁平配置声明的类型。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PropertyType {
    String,
    Number,
    Boolean,
    Array,
}

/// 配置声明里数组项的类型；只有字符串数组。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ArrayItemType {
    String,
}

/// 字符串数组项的声明。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArrayItems {
    #[serde(rename = "type")]
    pub kind: ArrayItemType,
}

/// 一项扁平配置属性。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ConfigurationProperty {
    #[serde(rename = "type")]
    pub kind: PropertyType,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<Value>,
    #[serde(rename = "enum", default, skip_serializing_if = "Option::is_none")]
    pub options: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub items: Option<ArrayItems>,
}

/// 清单声明的一组扁平配置。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PluginConfiguration {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default)]
    pub properties: BTreeMap<String, ConfigurationProperty>,
}

/// 插件包内 `METAINF` 清单。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    pub api_version: f64,
    pub id: String,
    pub version: String,
    pub entry: ManifestEntry,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub requires: Option<ManifestRequires>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub externals: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display: Option<ManifestDisplay>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skills: Option<Vec<ManifestSkill>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assets: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runtime: Option<ManifestRuntime>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub files: Option<Vec<ManifestFile>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub configuration: Option<PluginConfiguration>,
}

/// 插件投递到应用 inbox 的消息状态。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InboxStatus {
    Pending,
    Done,
    Failed,
}

/// 插件发布到应用 inbox 的一条消息（平台尚未分配 id）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InboxMessage {
    #[serde(rename = "externalID")]
    pub external_id: String,
    pub title: String,
    pub summary: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<InboxStatus>,
    #[serde(rename = "createdAt", default, skip_serializing_if = "Option::is_none")]
    pub created_at: Option<i64>,
    #[serde(rename = "expiresAt", default, skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<i64>,
    #[serde(
        default,
        deserialize_with = "optional_payload",
        skip_serializing_if = "Option::is_none"
    )]
    pub payload: Option<Value>,
}

/// 缺省反序列化为 `None`，显式 `null` 保留为 `Some(Value::Null)`，与 TS 区分
/// `undefined` 和 JSON `null` 的存储语义一致。
fn optional_payload<'de, D>(deserializer: D) -> Result<Option<Value>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Value::deserialize(deserializer).map(Some)
}

/// 窗口以某个插件身份发布 inbox 消息的载荷。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InboxPublish {
    #[serde(flatten)]
    pub message: InboxMessage,
    pub plugin: PluginId,
}

/// 应用 inbox 里的一条插件消息。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InboxRecord {
    pub id: String,
    pub plugin: PluginId,
    #[serde(rename = "externalID")]
    pub external_id: String,
    pub title: String,
    pub summary: String,
    pub status: InboxStatus,
    #[serde(rename = "createdAt")]
    pub created_at: i64,
    #[serde(rename = "expiresAt", default, skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<i64>,
    #[serde(
        default,
        deserialize_with = "optional_payload",
        skip_serializing_if = "Option::is_none"
    )]
    pub payload: Option<Value>,
    pub seen: bool,
    #[serde(rename = "updatedAt")]
    pub updated_at: i64,
}

/// `POST /api/plugin/check` 载荷。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginCheckRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
}

/// `POST /api/plugin/update` 载荷。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginUpdateRequest {
    pub targets: Vec<String>,
}

/// `POST /api/experimental/plugin/bundle` 中带校验信息的下载源。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BundleSource {
    pub url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
}

/// `POST /api/experimental/plugin/bundle` 载荷。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PluginBundleRequest {
    pub id: PluginId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bundle: Option<BundleSource>,
}

/// 插件 bundle 安装结果。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginInstallResponse {
    pub id: PluginId,
    pub version: String,
    pub path: String,
}

/// 只带插件 id 的请求（uninstall / reload / runtime/retry）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginIdRequest {
    pub id: PluginId,
}

/// 插件卸载结果。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginUninstallResponse {
    pub id: PluginId,
    pub removed: bool,
}

/// reload / runtime/retry 的响应。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginIdResponse {
    pub id: PluginId,
}

/// `GET /api/experimental/plugin/readme` 响应。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginReadmeResponse {
    pub details: String,
}

/// `POST /api/experimental/plugin/inbox/mark` 与 `delete` 载荷。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InboxIdRequest {
    pub id: String,
}

/// `POST /api/experimental/plugin/inbox/publish` 响应。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InboxPublishResponse {
    pub id: String,
}
