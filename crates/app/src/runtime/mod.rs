// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 前端运行时适配层（对应 Electron `packages/app/src/runtime`）。
//!
//! 统一收口平台能力、服务器连接、持久化与文案：功能域只经这里访问原生与
//! 远端世界，不直接碰 `platform`/`store`/`service`/`client` 的内部细节。
//!
//! 子模块对应关系：
//! - [`i18n`] → `runtime/i18n/{desktop-native,language}`
//! - [`persistence`] → `runtime/persistence/{storage,drafts}` 与
//!   `runtime/server/scope`
//! - [`server`] → `runtime/server/{registry,persistence,health,health-machine,
//!   plugin-machine}`
//! - [`platform`] → `runtime/platform/{platform,web}`

pub mod backend;
pub mod i18n;
pub mod persistence;
pub mod platform;
pub mod server;

/// 桌面原生文案支持的语言列表。
pub use i18n::DESKTOP_NATIVE_LOCALES;
/// 桌面原生文案包允许的最大字节数。
pub use i18n::DESKTOP_NATIVE_MAX_PAYLOAD_BYTES;
/// 桌面原生文案包。
pub use i18n::DesktopNativeBundle;
/// 解析桌面原生文案包时的错误。
pub use i18n::DesktopNativeBundleError;
/// 文案语言：英文或简体中文。
pub use i18n::Locale;
/// 默认语言（简体中文）。
pub use i18n::default_locale;
/// 取得某个语言的桌面原生文案包。
pub use i18n::desktop_native_bundle;
/// 列出桌面原生文案的全部键。
pub use i18n::desktop_native_keys;
/// 查询某个语言的桌面原生文案。
pub use i18n::desktop_native_message;
/// 把文案包展开成键值映射。
pub use i18n::desktop_native_messages;
/// 由浏览器语言列表选择桌面原生文案语言。
pub use i18n::detect_desktop_native_locale;
/// 由浏览器语言列表选择界面语言。
pub use i18n::detect_locale;
/// 启动时综合持久化设置与系统语言决定界面语言。
pub use i18n::detect_startup_locale;
/// 用参数替换原生文案中的占位符。
pub use i18n::format_native_message;
/// 解析菜单条目的显示名。
pub use i18n::menu_item_label;
/// 解析顶层菜单的显示名。
pub use i18n::menu_label;
/// 把任意语言标签规范化成受支持的语言。
pub use i18n::normalize_locale;
/// 解析并校验来自主进程的桌面原生文案包。
pub use i18n::parse_desktop_native_bundle;
/// 解析持久化的语言设置。
pub use i18n::read_stored_locale;

/// 可比较的目录路径键。
pub use crate::workspaces::paths::path_key;
/// 草稿里引用的媒体文件。
pub use persistence::BlobReference;
/// 命令目录存储键。
pub use persistence::COMMAND_CATALOG_KEY;
/// 每个草稿保存的键。
pub use persistence::DRAFT_PERSISTED_KEYS;
/// 草稿文档与媒体存储契约。
pub use persistence::DraftStore;
/// 全局持久化存储名。
pub use persistence::GLOBAL_STORAGE;
/// 首页置顶会话存储键。
pub use persistence::HOME_PINNED_SESSIONS_KEY;
/// 首页服务器折叠状态存储键。
pub use persistence::HOME_SERVERS_KEY;
/// 收件箱已解决项存储键。
pub use persistence::INBOX_RESOLVED_KEY;
/// 收件箱已读状态存储键。
pub use persistence::INBOX_SEEN_KEY;
/// 界面语言存储键。
pub use persistence::LANGUAGE_KEY;
/// 布局存储键。
pub use persistence::LAYOUT_KEY;
/// 旧版布局存储键（仅迁移来源）。
pub use persistence::LAYOUT_KEY_V6;
/// 应用自有本地存储键前缀。
pub use persistence::LOCAL_PREFIX;
/// 模型选择存储键。
pub use persistence::MODEL_KEY;
/// 内存草稿存储占位实现。
pub use persistence::MemoryDraftStore;
/// 插件服务器列表存储键。
pub use persistence::PLUGIN_SERVERS_KEY;
/// 持久化目标构造器。
pub use persistence::Persist;
/// 解析窗口作用域目标时的错误。
pub use persistence::PersistError;
/// 持久化目标描述。
pub use persistence::PersistTarget;
/// 侧栏会话顺序存储键。
pub use persistence::REPLICA_SIDEBAR_SESSIONS_KEY;
/// 服务器列表存储键。
pub use persistence::SERVER_KEY;
/// 旧版服务器列表存储键（仅迁移来源）。
pub use persistence::SERVER_KEY_V3;
/// 设置存储键。
pub use persistence::SETTINGS_KEY;
/// 作用域片段校验错误。
pub use persistence::ScopeError;
/// 带服务器作用域的持久化键。
pub use persistence::ScopedKey;
/// 服务器作用域。
pub use persistence::ServerScope;
/// 草稿存储读写错误。
pub use persistence::StoreError;
/// 窗口持久化存储名前缀。
pub use persistence::WINDOW_STORAGE;
/// FNV-1a 32 位校验和（36 进制）。
pub use persistence::checksum;
/// 草稿存储名。
pub use persistence::draft_storage;
/// 为窗口作用域目标补上存储名。
pub use persistence::resolve_window_target;
/// 拼接存储内实际落盘键。
pub use persistence::storage_entry_key;
/// 窗口存储名。
pub use persistence::window_storage;
/// 工作区存储名。
pub use persistence::workspace_storage;
/// 工作区存储的旧名别名。
pub use persistence::workspace_storage_aliases;

/// 插件连接等待登录的超时时间（毫秒）。
pub use server::PLUGIN_CONNECT_TIMEOUT_MS;
/// 插件条目纯值快照。
pub use server::PluginEntrySnapshot;
/// 插件服务器条目阶段（含 `ready`）。
pub use server::PluginEntryState;
/// 插件服务器状态机效果。
pub use server::PluginServerEffect;
/// 插件服务器状态机事件。
pub use server::PluginServerEvent;
/// 插件服务器状态机状态。
pub use server::PluginServerState;
/// 插件服务器报告的状态。
pub use server::PluginServerStatus;
/// 插件服务器状态机转移结果。
pub use server::PluginServerTransition;
/// 插件服务器不含 `ready` 的阶段。
pub use server::PluginStage;
/// 登录进行中时插件报告的阶段。
pub use server::ReportedStage;
/// retry 调用等待的目标。
pub use server::RetryWaiter;
/// 后台健康检查轮询间隔（毫秒）。
pub use server::SERVER_HEALTH_POLL_MS;
/// 应用列表中的服务器连接。
pub use server::ServerConnection;
/// 健康检查绑定的端点快照。
pub use server::ServerEndpoint;
/// 界面看到的服务器健康状态。
pub use server::ServerHealth;
/// 健康检查状态机效果。
pub use server::ServerHealthEffect;
/// 健康检查状态机事件。
pub use server::ServerHealthEvent;
/// 健康检查输入。
pub use server::ServerHealthInput;
/// 单个服务器的健康检查槽位。
pub use server::ServerHealthSlot;
/// 健康检查状态机的状态。
pub use server::ServerHealthState;
/// 健康检查状态机转移结果。
pub use server::ServerHealthTransition;
/// HTTP 基础端点。
pub use server::ServerHttpBase;
/// 服务器行状态标记。
pub use server::ServerIndicator;
/// 服务器连接键。
pub use server::ServerKey;
/// 当前服务器名称的回退信息。
pub use server::ServerLabelCurrent;
/// 被接受的探测答案与凭据。
pub use server::ServerProbe;
/// 一次健康探测的答案。
pub use server::ServerProbeResult;
/// 服务器列表存储与变更入口。
pub use server::ServerRegistry;
/// 服务器列表持久化状态。
pub use server::ServerState;
/// 旧版目录记录。
pub use server::StoredProject;
/// 是否为内置 sidecar 服务器。
pub use server::builtin;
/// 插件服务器是否可以发起登录。
pub use server::can_authenticate_plugin_server;
/// 判断服务器是否可移除。
pub use server::can_remove_server;
/// 服务器是否可以使用。
pub use server::can_use_server;
/// 探测 HTTP 服务器健康状态。
pub use server::check_server_health;
/// 由插件条目快照创建初始状态。
pub use server::create_plugin_server_state;
/// 创建空的健康检查状态。
pub use server::create_server_health_state;
/// 端点凭据串。
pub use server::endpoint_credentials;
/// 服务器是否失败。
pub use server::is_server_failed;
/// 服务器是否健康。
pub use server::is_server_healthy;
/// 服务器是否不兼容。
pub use server::is_server_incompatible;
/// 服务器是否未授权。
pub use server::is_server_unauthorized;
/// 服务器是否为本机侧服务器。
pub use server::local;
/// 回环地址的规范来源。
pub use server::loopback_origin;
/// 规范化用户输入的服务器地址。
pub use server::normalize_server_url;
/// 合并启动参数与持久化服务器列表。
pub use server::resolve_server_list;
/// 首页可见的服务器列表。
pub use server::resolve_visible_servers;
/// 应用看到的插件服务器状态。
pub use server::select_plugin_status;
/// 把槽位折叠为界面健康状态。
pub use server::select_server_health;
/// 服务器健康排序权重。
pub use server::select_server_health_rank;
/// 每个服务器当前的健康状态。
pub use server::select_server_health_record;
/// 服务器报告的主机名。
pub use server::select_server_hostname;
/// 选择服务器行状态标记。
pub use server::select_server_indicator;
/// 服务器报告的版本。
pub use server::select_server_version;
/// 切换器与标题使用的服务器名称。
pub use server::server_label;
/// 服务器列表中的名称。
pub use server::server_name;
/// 插件服务器状态转移。
pub use server::transition_plugin_server;
/// 健康检查状态转移。
pub use server::transition_server_health;

/// 附件选择结果。
pub use platform::AttachmentSelection;
/// 剪贴板图片。
pub use platform::ClipboardImage;
/// 原生右键菜单项。
pub use platform::ContextMenuItem;
/// 原生右键菜单项类型。
pub use platform::ContextMenuItemType;
/// 桌面缩放档位的基准倍率。
pub use platform::DESKTOP_ZOOM_BASE;
/// 全部可选缩放档位。
pub use platform::DESKTOP_ZOOM_LEVELS;
/// 桌面菜单动作。
pub use platform::DesktopMenuAction;
/// 桌面菜单复选项。
pub use platform::DesktopMenuToggle;
/// 桌面操作系统。
pub use platform::DesktopOs;
/// 桌面平台实现。
pub use platform::DesktopPlatform;
/// 桌面界面缩放档位。
pub use platform::DesktopZoomLevel;
/// 主进程诊断时钟。
pub use platform::DiagnosticsClock;
/// 渲染进程致命错误记录。
pub use platform::FatalRendererErrorLog;
/// 被排除文件说明。
pub use platform::KnowledgeDiscard;
/// 文件被排除的原因。
pub use platform::KnowledgeDiscardReason;
/// 已保留文档的文本与指纹。
pub use platform::KnowledgeDocument;
/// 知识库文档类型。
pub use platform::KnowledgeDocumentKind;
/// 导入知识库路径的输入。
pub use platform::KnowledgeImportInput;
/// 导入进度事件。
pub use platform::KnowledgeImportProgress;
/// 一次知识库导入的结果。
pub use platform::KnowledgeImportResult;
/// 导入流程阶段。
pub use platform::KnowledgeImportStage;
/// 一次导入的统计。
pub use platform::KnowledgeImportStats;
/// 单个知识库的本地变更。
pub use platform::KnowledgeLocalChange;
/// 知识库来源选择结果。
pub use platform::KnowledgeSourcePick;
/// 知识库同步标记输入。
pub use platform::KnowledgeSyncInput;
/// 服务端已知文档的身份。
pub use platform::KnownDocument;
/// 主进程诊断快照。
pub use platform::MainDiagnosticsSnapshot;
/// 右键菜单屏幕坐标。
pub use platform::MenuPosition;
/// 附件选择器选项。
pub use platform::OpenAttachmentPickerOptions;
/// 目录选择器选项。
pub use platform::OpenDirectoryPickerOptions;
/// 文件路径选择器选项。
pub use platform::OpenFilePathPickerOptions;
/// 文件/目录选择器返回值。
pub use platform::PickerPaths;
/// 运行期平台句柄。
pub use platform::Platform;
/// 平台能力集合。
pub use platform::PlatformApi;
/// 平台能力调用错误。
pub use platform::PlatformError;
/// 平台类型（Web / 桌面）。
pub use platform::PlatformKind;
/// 保存文件选择器选项。
pub use platform::SaveFilePickerOptions;
/// 桌面更新信息。
pub use platform::UpdateInfo;
/// 自动更新状态。
pub use platform::UpdateStatus;
/// Web 平台实现。
pub use platform::WebPlatform;
/// 把 GPUI keystroke 转成菜单展示文本。
pub use platform::accelerator_label;
/// 标题栏平铺的顶层菜单。
pub use platform::bar_menu_definitions;
/// 按标识查找菜单条目。
pub use platform::find_menu_item;
/// 用系统默认浏览器打开 URL。
pub use platform::open_in_browser;
/// 指定平台上可见的顶层菜单。
pub use platform::visible_menu_definitions;
