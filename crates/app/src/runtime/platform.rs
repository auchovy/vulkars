// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 平台能力适配层：把桌面主进程能力与 Web 降级统一成一套接口。
//!
//! 对应 Electron 侧：
//! - `packages/app/src/runtime/platform/platform.tsx`
//! - `packages/app/src/runtime/platform/web.ts`
//! - `packages/app/src/shell/commands/desktop-menu.ts`
//!
//! 当前 `platform` crate 只有菜单数据是真实实现，其余原生能力尚未接线：
//! [`PlatformApi`] 的默认实现返回 [`PlatformError::Unsupported`] 或安全默认值，
//! 菜单查询函数直接委托 `platform::menu`。

use std::fmt;

use crate::plugin::Bridge;

/// 平台能力调用失败的原因。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlatformError {
    /// 当前平台或尚未接线的能力不支持该调用。
    Unsupported(&'static str),
    /// 原生调用返回失败。
    Failed(String),
    /// 窗口级操作缺少窗口 ID。
    MissingWindowId,
}

impl PlatformError {
    /// 构造一个“不支持”错误。
    pub fn unsupported(capability: &'static str) -> Self {
        Self::Unsupported(capability)
    }
}

impl fmt::Display for PlatformError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported(capability) => {
                write!(f, "当前平台不支持该能力：{capability}")
            }
            Self::Failed(message) => write!(f, "平台调用失败：{message}"),
            Self::MissingWindowId => f.write_str("窗口级操作缺少窗口 ID"),
        }
    }
}

impl std::error::Error for PlatformError {}

/// 平台类型。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlatformKind {
    /// 浏览器/Web 版。
    Web,
    /// 桌面客户端。
    Desktop,
}

impl PlatformKind {
    /// 字符串形式，与 Electron 的 `platform` 字段一致。
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Web => "web",
            Self::Desktop => "desktop",
        }
    }
}

/// 桌面操作系统。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DesktopOs {
    /// macOS。
    Macos,
    /// Windows。
    Windows,
    /// Linux。
    Linux,
}

impl DesktopOs {
    /// 当前构建所在的操作系统。
    pub fn host() -> Option<Self> {
        if cfg!(target_os = "macos") {
            Some(Self::Macos)
        } else if cfg!(target_os = "windows") {
            Some(Self::Windows)
        } else if cfg!(target_os = "linux") {
            Some(Self::Linux)
        } else {
            None
        }
    }

    /// 字符串形式。
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Macos => "macos",
            Self::Windows => "windows",
            Self::Linux => "linux",
        }
    }
}

/// 文件/目录选择器的返回值（对应 `PickerPaths`）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PickerPaths {
    /// 用户取消。
    None,
    /// 选择了一个路径。
    Single(String),
    /// 选择了多个路径。
    Multiple(Vec<String>),
}

impl PickerPaths {
    /// 返回选中的路径列表；取消时为空。
    pub fn into_paths(self) -> Vec<String> {
        match self {
            Self::None => Vec::new(),
            Self::Single(path) => vec![path],
            Self::Multiple(paths) => paths,
        }
    }
}

/// 目录选择器选项。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OpenDirectoryPickerOptions {
    /// 对话框标题。
    pub title: Option<String>,
    /// 是否允许多选。
    pub multiple: bool,
}

/// 附件选择器选项。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OpenAttachmentPickerOptions {
    /// 对话框标题。
    pub title: Option<String>,
    /// 是否允许多选。
    pub multiple: bool,
    /// 接受的 MIME 类型。
    pub accept: Vec<String>,
    /// 接受的扩展名。
    pub extensions: Vec<String>,
    /// 默认打开目录。
    pub default_path: Option<String>,
}

/// 文件路径选择器选项。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OpenFilePathPickerOptions {
    /// 对话框标题。
    pub title: Option<String>,
    /// 是否允许多选。
    pub multiple: bool,
    /// 过滤的扩展名。
    pub extensions: Vec<String>,
}

/// 保存文件选择器选项。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SaveFilePickerOptions {
    /// 对话框标题。
    pub title: Option<String>,
    /// 默认保存路径。
    pub default_path: Option<String>,
}

/// 原生右键菜单项类型。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContextMenuItemType {
    /// 普通菜单项。
    Normal,
    /// 分隔线。
    Separator,
}

/// 原生右键菜单的一项；选中后回报其 `id`。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ContextMenuItem {
    /// 菜单项 ID。
    pub id: Option<String>,
    /// 显示文本。
    pub label: Option<String>,
    /// 菜单项类型；缺省为普通项。
    pub item_type: Option<ContextMenuItemType>,
    /// 是否可用。
    pub enabled: Option<bool>,
    /// 尾部显示的快捷键文本，例如 `Alt+CmdOrCtrl+R`。
    pub accelerator: Option<String>,
    /// 图标名称。
    pub icon: Option<String>,
    /// 子菜单；存在时该项不是点击目标。
    pub submenu: Vec<ContextMenuItem>,
}

/// 右键菜单弹出的屏幕坐标。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MenuPosition {
    /// 横坐标。
    pub x: f64,
    /// 纵坐标。
    pub y: f64,
}

/// 自动更新的状态。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateStatus {
    /// 空闲。
    Idle,
    /// 发现新版本。
    Available,
    /// 正在下载。
    Downloading,
    /// 已下载，等待安装。
    Ready,
    /// 出错。
    Error,
}

/// 桌面更新信息。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdateInfo {
    /// 当前状态。
    pub status: UpdateStatus,
    /// 可用版本。
    pub version: Option<String>,
    /// 下载百分比；未知长度时缺省。
    pub percent: Option<u8>,
    /// 错误信息。
    pub error: Option<String>,
}

impl Default for UpdateInfo {
    fn default() -> Self {
        Self {
            status: UpdateStatus::Idle,
            version: None,
            percent: None,
            error: None,
        }
    }
}

/// 渲染进程致命错误记录。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FatalRendererErrorLog {
    /// 错误文本。
    pub error: String,
    /// 出错页面地址。
    pub url: String,
    /// 应用版本。
    pub version: Option<String>,
    /// 平台类型。
    pub platform: PlatformKind,
    /// 桌面操作系统。
    pub os: Option<DesktopOs>,
}

/// 主进程诊断信息中的时钟部分。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DiagnosticsClock {
    /// 墙上时间戳。
    pub wall: u64,
    /// 进程运行时长。
    pub uptime: u64,
    /// 采集时刻的 ISO 文本。
    pub captured_at: String,
}

/// 主进程诊断快照。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MainDiagnosticsSnapshot {
    /// 时钟信息。
    pub clock: DiagnosticsClock,
}

/// 知识库文档类型。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KnowledgeDocumentKind {
    /// 文档。
    Document,
    /// 表格。
    Spreadsheet,
    /// 纯文本。
    Text,
}

/// 已保留文档的文本与指纹。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KnowledgeDocument {
    /// 库内路径。
    pub path: String,
    /// 文档名。
    pub name: String,
    /// 字节大小。
    pub size: u64,
    /// 文档类型。
    pub kind: KnowledgeDocumentKind,
    /// 来源目录；单独导入的文件为空。
    pub root: String,
    /// 原始绝对路径。
    pub source: String,
    /// 空白无关的内容摘要。
    pub hash: String,
    /// 64 位 SimHash，16 个十六进制字符。
    pub signature: String,
    /// 规范文本长度。
    pub length: usize,
    /// 提取出的文本。
    pub text: String,
}

/// 服务端已知文档的身份。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KnownDocument {
    /// 库内路径。
    pub path: String,
    /// 原始绝对路径。
    pub source: String,
    /// 内容摘要。
    pub hash: String,
    /// SimHash 签名。
    pub signature: String,
    /// 规范文本长度。
    pub length: usize,
}

/// 单个知识库的本地变更。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KnowledgeLocalChange {
    /// 知识库 ID。
    pub library_id: String,
    /// 来源目录或文件。
    pub sources: Vec<String>,
    /// 发生变更的文档。
    pub documents: Vec<KnowledgeDocument>,
}

/// 一次导入的统计。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KnowledgeImportStats {
    /// 扫描文件数。
    pub scanned: usize,
    /// 保留文件数。
    pub kept: usize,
    /// 内容重复数。
    pub duplicates: usize,
    /// 近似重复数。
    pub similar: usize,
    /// 跳过数。
    pub skipped: usize,
}

/// 文件被排除的原因。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KnowledgeDiscardReason {
    /// 完全重复。
    Duplicate,
    /// 近似重复。
    Similar,
    /// 不支持的类型。
    Unsupported,
    /// 噪声文件。
    Noise,
    /// 文件过大。
    TooLarge,
    /// 空文件。
    Empty,
}

/// 被导入排除的文件说明。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KnowledgeDiscard {
    /// 排除原因。
    pub reason: KnowledgeDiscardReason,
    /// 原始绝对路径。
    pub path: String,
    /// 文件名。
    pub name: String,
    /// 重复或近似匹配的库内文档路径。
    pub matched: Option<String>,
}

/// 导入流程阶段。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KnowledgeImportStage {
    /// 遍历目录。
    Scan,
    /// 读取并转换文档。
    Convert,
    /// 比较去重。
    Dedupe,
    /// 结束。
    Done,
}

/// 一次导入的进度事件。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KnowledgeImportProgress {
    /// 知识库 ID。
    pub library_id: String,
    /// 当前阶段。
    pub stage: KnowledgeImportStage,
    /// 当前目录或文档。
    pub current: String,
    /// 已处理数量。
    pub processed: usize,
    /// 总数；目录遍历阶段为 0。
    pub total: usize,
    /// 已保留数量。
    pub kept: usize,
    /// 重复数量。
    pub duplicates: usize,
    /// 近似重复数量。
    pub similar: usize,
    /// 跳过数量。
    pub skipped: usize,
}

/// 知识库来源选择结果。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KnowledgeSourcePick {
    /// 选中的路径。
    pub paths: Vec<String>,
}

/// 导入知识库路径的输入。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KnowledgeImportInput {
    /// 目标知识库 ID。
    pub library_id: String,
    /// 要导入的路径。
    pub paths: Vec<String>,
    /// 服务端已有的文档身份。
    pub known: Vec<KnownDocument>,
}

/// 一次知识库导入的结果。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KnowledgeImportResult {
    /// 保留的文档。
    pub documents: Vec<KnowledgeDocument>,
    /// 统计信息。
    pub stats: KnowledgeImportStats,
    /// 被排除的文件。
    pub discards: Vec<KnowledgeDiscard>,
}

/// 同步标记输入。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KnowledgeSyncInput {
    /// 知识库 ID。
    pub library_id: String,
    /// 涉及的路径。
    pub paths: Vec<String>,
}

/// 剪贴板图片。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClipboardImage {
    /// 图片字节。
    pub bytes: Vec<u8>,
    /// MIME 类型。
    pub mime: String,
}

/// 附件选择结果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AttachmentSelection {
    /// 本地路径。
    pub path: String,
    /// 文件名。
    pub name: String,
    /// MIME 类型。
    pub mime: String,
    /// 文件字节。
    pub bytes: Vec<u8>,
}

/// 桌面界面缩放档位，对应 TS `desktopZoomLevels`。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DesktopZoomLevel(f32);

/// 桌面缩放档位渲染时的基准倍率，对应 TS `desktopZoomBase`。
pub const DESKTOP_ZOOM_BASE: f32 = 1.1;

/// 全部可选缩放档位。
pub const DESKTOP_ZOOM_LEVELS: [DesktopZoomLevel; 11] = [
    DesktopZoomLevel(0.5),
    DesktopZoomLevel(0.67),
    DesktopZoomLevel(0.75),
    DesktopZoomLevel(0.8),
    DesktopZoomLevel(0.9),
    DesktopZoomLevel(1.0),
    DesktopZoomLevel(1.1),
    DesktopZoomLevel(1.25),
    DesktopZoomLevel(1.5),
    DesktopZoomLevel(1.75),
    DesktopZoomLevel(2.0),
];

impl DesktopZoomLevel {
    /// 按数值构造档位；不在预设列表内时返回 `None`。
    pub fn new(level: f32) -> Option<Self> {
        DESKTOP_ZOOM_LEVELS
            .iter()
            .copied()
            .find(|item| (item.0 - level).abs() < 0.001)
    }

    /// 档位数值。
    pub fn value(self) -> f32 {
        self.0
    }

    /// 该档位渲染时对应的界面缩放倍率（含基准 1.1），对应 TS `desktopZoomFactor`。
    pub fn factor(self) -> f32 {
        self.0 * DESKTOP_ZOOM_BASE
    }

    /// 从 Web 内容读回的倍率换算成档位比较尺度，对应 TS `desktopZoomLevelFactor`。
    pub fn level_factor(factor: f32) -> f32 {
        factor / DESKTOP_ZOOM_BASE
    }

    /// 从档位比较尺度取更大一档，对应 TS `nextDesktopZoomLevel(factor, "in")`。
    pub fn next_in(level_factor: f32) -> Self {
        DESKTOP_ZOOM_LEVELS
            .iter()
            .copied()
            .find(|item| item.0 > level_factor + 0.01)
            .unwrap_or(DESKTOP_ZOOM_LEVELS[10])
    }

    /// 从档位比较尺度取更小一档，对应 TS `nextDesktopZoomLevel(factor, "out")`。
    pub fn next_out(level_factor: f32) -> Self {
        DESKTOP_ZOOM_LEVELS
            .iter()
            .rev()
            .copied()
            .find(|item| item.0 < level_factor - 0.01)
            .unwrap_or(DESKTOP_ZOOM_LEVELS[0])
    }
}

impl Default for DesktopZoomLevel {
    fn default() -> Self {
        Self(1.0)
    }
}

/// 桌面菜单动作，对应 TS `DesktopMenuAction`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DesktopMenuAction {
    /// 重新启动应用。
    AppRelaunch,
    /// 撤销。
    EditUndo,
    /// 重做。
    EditRedo,
    /// 剪切。
    EditCut,
    /// 复制。
    EditCopy,
    /// 粘贴。
    EditPaste,
    /// 删除。
    EditDelete,
    /// 全选。
    EditSelectAll,
    /// 重新加载视图。
    ViewReload,
    /// 切换开发者工具。
    ViewToggleDevTools,
    /// 重置缩放。
    ViewResetZoom,
    /// 放大。
    ViewZoomIn,
    /// 缩小。
    ViewZoomOut,
    /// 切换全屏。
    ViewToggleFullscreen,
    /// 新建窗口。
    WindowNew,
    /// 关闭窗口。
    WindowClose,
    /// 最小化窗口。
    WindowMinimize,
    /// 切换最大化。
    WindowToggleMaximize,
}

impl DesktopMenuAction {
    /// 与 TS 一致的字符串标识。
    pub fn as_str(self) -> &'static str {
        match self {
            Self::AppRelaunch => "app.relaunch",
            Self::EditUndo => "edit.undo",
            Self::EditRedo => "edit.redo",
            Self::EditCut => "edit.cut",
            Self::EditCopy => "edit.copy",
            Self::EditPaste => "edit.paste",
            Self::EditDelete => "edit.delete",
            Self::EditSelectAll => "edit.selectAll",
            Self::ViewReload => "view.reload",
            Self::ViewToggleDevTools => "view.toggleDevTools",
            Self::ViewResetZoom => "view.resetZoom",
            Self::ViewZoomIn => "view.zoomIn",
            Self::ViewZoomOut => "view.zoomOut",
            Self::ViewToggleFullscreen => "view.toggleFullscreen",
            Self::WindowNew => "window.new",
            Self::WindowClose => "window.close",
            Self::WindowMinimize => "window.minimize",
            Self::WindowToggleMaximize => "window.toggleMaximize",
        }
    }
}

/// 桌面菜单复选项，对应 TS `DesktopMenuToggle`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DesktopMenuToggle {
    /// 性能分析开关。
    PerfMonitor,
}

impl DesktopMenuToggle {
    /// 字符串标识。
    pub fn as_str(self) -> &'static str {
        match self {
            Self::PerfMonitor => "perfMonitor",
        }
    }
}

/// 平台能力集合。
///
/// 所有方法的默认实现都返回未接线错误或安全默认值；真实原生能力接入后
/// 在 [`DesktopPlatform`] 上覆写。
pub trait PlatformApi {
    /// 应用版本。
    fn version(&self) -> Option<&str> {
        None
    }

    /// 桌面插件桥；Web 与未接线时为 `None`。
    fn plugins(&self) -> Option<&dyn Bridge> {
        None
    }

    /// 在系统默认应用中打开网页或邮件地址。
    fn open_external(&self, _url: &str) -> Result<(), PlatformError> {
        Err(PlatformError::unsupported("open_external"))
    }

    /// 打开认证页面，返回是否成功唤起浏览器。
    fn open_browser(&self, _url: &str) -> Result<bool, PlatformError> {
        Err(PlatformError::unsupported("open_browser"))
    }

    /// 用本地应用打开路径。
    fn open_path(
        &self,
        _path: &str,
        _app: Option<&str>,
    ) -> Result<(), PlatformError> {
        Err(PlatformError::unsupported("open_path"))
    }

    /// 在默认应用中打开本地文件 URL。
    fn open_local_file(&self, _url: &str) -> Result<(), PlatformError> {
        Err(PlatformError::unsupported("open_local_file"))
    }

    /// 在系统文件管理器中定位路径；路径不存在时返回 `false`。
    fn reveal_path(&self, _path: &str) -> Result<bool, PlatformError> {
        Err(PlatformError::unsupported("reveal_path"))
    }

    /// 打开保存对话框并把内容写入所选路径。
    fn save_file(
        &self,
        _opts: &SaveFilePickerOptions,
        _content: &str,
    ) -> Result<bool, PlatformError> {
        Err(PlatformError::unsupported("save_file"))
    }

    /// 打开目录选择器。
    fn open_directory_picker_dialog(
        &self,
        _opts: Option<&OpenDirectoryPickerOptions>,
    ) -> Result<PickerPaths, PlatformError> {
        Err(PlatformError::unsupported(
            "open_directory_picker_dialog",
        ))
    }

    /// 打开文件路径选择器，返回选中路径；取消时 `None`。
    fn open_file_path_picker_dialog(
        &self,
        _opts: &OpenFilePathPickerOptions,
    ) -> Result<Option<Vec<String>>, PlatformError> {
        Err(PlatformError::unsupported(
            "open_file_path_picker_dialog",
        ))
    }

    /// 打开附件选择器并读取所选文件。
    fn open_attachment_picker_dialog(
        &self,
        _opts: &OpenAttachmentPickerOptions,
    ) -> Result<Vec<AttachmentSelection>, PlatformError> {
        Err(PlatformError::unsupported(
            "open_attachment_picker_dialog",
        ))
    }

    /// 写入文本到系统剪贴板。
    fn write_clipboard_text(
        &self,
        _text: &str,
    ) -> Result<(), PlatformError> {
        Err(PlatformError::unsupported("write_clipboard_text"))
    }

    /// 读取剪贴板里的图片。
    fn read_clipboard_image(
        &self,
    ) -> Result<Option<ClipboardImage>, PlatformError> {
        Err(PlatformError::unsupported("read_clipboard_image"))
    }

    /// 发送系统通知。
    fn notify(
        &self,
        _title: &str,
        _description: Option<&str>,
    ) -> Result<(), PlatformError> {
        Err(PlatformError::unsupported("notify"))
    }

    /// 列出系统已安装的字体家族。
    fn list_system_fonts(&self) -> Result<Vec<String>, PlatformError> {
        Err(PlatformError::unsupported("list_system_fonts"))
    }

    /// 重新检查更新。
    fn update_check(&self) -> Result<UpdateInfo, PlatformError> {
        Err(PlatformError::unsupported("update_check"))
    }

    /// 下载已发现的更新。
    fn update_download(&self) -> Result<UpdateInfo, PlatformError> {
        Err(PlatformError::unsupported("update_download"))
    }

    /// 交给系统安装已下载的更新。
    fn update_open(&self) -> Result<bool, PlatformError> {
        Err(PlatformError::unsupported("update_open"))
    }

    /// 导出诊断日志，返回导出文件路径。
    fn export_debug_logs(&self) -> Result<String, PlatformError> {
        Err(PlatformError::unsupported("export_debug_logs"))
    }

    /// 写入渲染进程诊断文件，返回绝对路径。
    fn write_diagnostics(
        &self,
        _name: &str,
        _content: &str,
    ) -> Result<String, PlatformError> {
        Err(PlatformError::unsupported("write_diagnostics"))
    }

    /// 读取主进程侧诊断快照。
    fn read_diagnostics_main(
        &self,
    ) -> Result<MainDiagnosticsSnapshot, PlatformError> {
        Err(PlatformError::unsupported("read_diagnostics_main"))
    }

    /// 重新启动应用。
    fn restart(&self) -> Result<(), PlatformError> {
        Err(PlatformError::unsupported("restart"))
    }

    /// Web 内容当前缩放倍率（含基准 1.1），对应 TS `webviewZoom`。
    fn webview_zoom(&self) -> Result<f32, PlatformError> {
        Ok(DesktopZoomLevel::default().factor())
    }

    /// 保存的界面缩放档位，对应 TS `zoomLevel`。
    fn zoom_level(&self) -> Result<DesktopZoomLevel, PlatformError> {
        Ok(DesktopZoomLevel::default())
    }

    /// 保存缩放档位并应用到所有窗口。
    fn set_zoom_level(
        &self,
        _level: DesktopZoomLevel,
    ) -> Result<(), PlatformError> {
        Err(PlatformError::unsupported("set_zoom_level"))
    }

    /// 桌面窗口当前是否全屏。
    fn window_fullscreen(&self) -> Result<bool, PlatformError> {
        Ok(false)
    }

    /// 是否允许原生捏合/Ctrl 滚轮缩放。
    fn get_pinch_zoom_enabled(&self) -> Result<bool, PlatformError> {
        Err(PlatformError::unsupported("get_pinch_zoom_enabled"))
    }

    /// 设置是否允许原生捏合/Ctrl 滚轮缩放。
    fn set_pinch_zoom_enabled(
        &self,
        _enabled: bool,
    ) -> Result<(), PlatformError> {
        Err(PlatformError::unsupported("set_pinch_zoom_enabled"))
    }

    /// 原生拼写检查是否开启。
    fn get_spellcheck_enabled(&self) -> Result<bool, PlatformError> {
        Err(PlatformError::unsupported("get_spellcheck_enabled"))
    }

    /// 开关原生拼写检查。
    fn set_spellcheck_enabled(
        &self,
        _enabled: bool,
    ) -> Result<(), PlatformError> {
        Err(PlatformError::unsupported("set_spellcheck_enabled"))
    }

    /// 从应用界面触发桌面菜单动作。
    fn run_desktop_menu_action(
        &self,
        _action: DesktopMenuAction,
    ) -> Result<(), PlatformError> {
        Err(PlatformError::unsupported("run_desktop_menu_action"))
    }

    /// 同步原生菜单复选项状态。
    fn set_desktop_menu_toggle(
        &self,
        _toggle: DesktopMenuToggle,
        _enabled: bool,
    ) -> Result<(), PlatformError> {
        Err(PlatformError::unsupported("set_desktop_menu_toggle"))
    }

    /// 在指针位置显示原生右键菜单，返回选中项 ID。
    fn show_context_menu(
        &self,
        _items: &[ContextMenuItem],
        _position: Option<MenuPosition>,
    ) -> Result<Option<String>, PlatformError> {
        Err(PlatformError::unsupported("show_context_menu"))
    }

    /// 选择知识库来源目录与文件。
    fn pick_knowledge_sources(
        &self,
    ) -> Result<KnowledgeSourcePick, PlatformError> {
        Err(PlatformError::unsupported("pick_knowledge_sources"))
    }

    /// 导入知识库路径。
    fn import_knowledge_paths(
        &self,
        _input: &KnowledgeImportInput,
    ) -> Result<KnowledgeImportResult, PlatformError> {
        Err(PlatformError::unsupported("import_knowledge_paths"))
    }

    /// 查询知识库导入进度。
    fn knowledge_import_status(
        &self,
        _library_id: &str,
    ) -> Result<Option<KnowledgeImportProgress>, PlatformError> {
        Err(PlatformError::unsupported("knowledge_import_status"))
    }

    /// 订阅知识库导入进度，返回取消订阅句柄。
    fn on_knowledge_import_progress(
        &self,
        _callback: Box<dyn Fn(&KnowledgeImportProgress) + Send + Sync>,
    ) -> Result<u64, PlatformError> {
        Err(PlatformError::unsupported(
            "on_knowledge_import_progress",
        ))
    }

    /// 恢复所有知识库的本地监听并返回离线变更。
    fn resume_knowledge_sync(
        &self,
    ) -> Result<Vec<KnowledgeLocalChange>, PlatformError> {
        Err(PlatformError::unsupported("resume_knowledge_sync"))
    }

    /// 上报服务端已持有的文件。
    fn mark_knowledge_synced(
        &self,
        _input: &KnowledgeSyncInput,
    ) -> Result<usize, PlatformError> {
        Err(PlatformError::unsupported("mark_knowledge_synced"))
    }

    /// 忘记已删除文档的来源文件。
    fn forget_knowledge_files(
        &self,
        _input: &KnowledgeSyncInput,
    ) -> Result<usize, PlatformError> {
        Err(PlatformError::unsupported("forget_knowledge_files"))
    }

    /// 订阅知识库本地变更，返回取消订阅句柄。
    fn on_knowledge_local_changes(
        &self,
        _callback: Box<dyn Fn(&KnowledgeLocalChange) + Send + Sync>,
    ) -> Result<u64, PlatformError> {
        Err(PlatformError::unsupported(
            "on_knowledge_local_changes",
        ))
    }

    /// 检查本机是否存在某个编辑器应用。
    fn check_app_exists(
        &self,
        _app_name: &str,
    ) -> Result<bool, PlatformError> {
        Err(PlatformError::unsupported("check_app_exists"))
    }

    /// 请求麦克风权限。
    fn request_microphone(&self) -> Result<bool, PlatformError> {
        Err(PlatformError::unsupported("request_microphone"))
    }

    /// 通知主进程语音通话状态。
    fn set_voice_call_active(
        &self,
        _active: bool,
    ) -> Result<(), PlatformError> {
        Err(PlatformError::unsupported("set_voice_call_active"))
    }

    /// 移动 macOS 红绿灯按钮位置。
    fn set_traffic_lights_position(
        &self,
        _x: f64,
        _y: f64,
    ) -> Result<(), PlatformError> {
        Err(PlatformError::unsupported(
            "set_traffic_lights_position",
        ))
    }

    /// 设置原生标题栏控件颜色；`None` 跟随主题。
    fn set_titlebar_controls(
        &self,
        _color: Option<&str>,
    ) -> Result<(), PlatformError> {
        Err(PlatformError::unsupported("set_titlebar_controls"))
    }

    /// 强制交互元素显示焦点样式。
    fn set_force_focus(
        &self,
        _enabled: bool,
    ) -> Result<(), PlatformError> {
        Err(PlatformError::unsupported("set_force_focus"))
    }

    /// 记录致命渲染错误。
    fn record_fatal_renderer_error(
        &self,
        _error: &FatalRendererErrorLog,
    ) -> Result<(), PlatformError> {
        Err(PlatformError::unsupported(
            "record_fatal_renderer_error",
        ))
    }

    /// 订阅原生拖拽取消事件，返回取消订阅句柄。
    fn on_drag_cancel(
        &self,
        _callback: Box<dyn Fn() + Send + Sync>,
    ) -> Result<u64, PlatformError> {
        Err(PlatformError::unsupported("on_drag_cancel"))
    }
}

/// Web 平台实现：所有原生能力降级为默认值或“不支持”。
#[derive(Clone, Debug, Default)]
pub struct WebPlatform {
    /// 应用版本。
    pub version: Option<String>,
}

impl WebPlatform {
    /// 创建一个 Web 平台实例。
    pub fn new() -> Self {
        Self::default()
    }
}

impl PlatformApi for WebPlatform {
    fn version(&self) -> Option<&str> {
        self.version.as_deref()
    }
}

/// 桌面平台实现。
///
/// `window_id` 是窗口作用域持久化所需的稳定窗口标识。除菜单数据外，
/// 原生能力将在主进程接线后逐个覆写 [`PlatformApi`]。
#[derive(Clone, Debug)]
pub struct DesktopPlatform {
    /// 窗口稳定标识。
    pub window_id: String,
    /// 运行平台。
    pub os: Option<DesktopOs>,
    /// 应用版本。
    pub version: Option<String>,
}

impl DesktopPlatform {
    /// 为指定窗口创建桌面平台实例。
    pub fn new(window_id: impl Into<String>) -> Self {
        Self {
            window_id: window_id.into(),
            os: DesktopOs::host(),
            version: None,
        }
    }

    /// 窗口稳定标识。
    pub fn window_id(&self) -> &str {
        &self.window_id
    }
}

impl PlatformApi for DesktopPlatform {
    fn version(&self) -> Option<&str> {
        self.version.as_deref()
    }
}

/// 运行期平台句柄：Web 或桌面。
#[derive(Clone, Debug)]
pub enum Platform {
    /// 浏览器/Web 版。
    Web(WebPlatform),
    /// 桌面客户端。
    Desktop(DesktopPlatform),
}

impl Platform {
    /// 构造 Web 平台。
    pub fn web() -> Self {
        Self::Web(WebPlatform::new())
    }

    /// 构造桌面平台。
    pub fn desktop(window_id: impl Into<String>) -> Self {
        Self::Desktop(DesktopPlatform::new(window_id))
    }

    /// 平台类型。
    pub fn kind(&self) -> PlatformKind {
        match self {
            Self::Web(_) => PlatformKind::Web,
            Self::Desktop(_) => PlatformKind::Desktop,
        }
    }

    /// 窗口稳定标识；Web 没有窗口 ID。
    pub fn window_id(&self) -> Option<&str> {
        match self {
            Self::Web(_) => None,
            Self::Desktop(desktop) => Some(desktop.window_id()),
        }
    }

    /// 取得能力接口。
    pub fn api(&self) -> &dyn PlatformApi {
        match self {
            Self::Web(web) => web,
            Self::Desktop(desktop) => desktop,
        }
    }
}

/// 指定平台上可见的顶层菜单，委托 `platform::menu`。
pub fn visible_menu_definitions(
    host: ::platform::menu::Platform,
) -> Vec<&'static ::platform::menu::Menu> {
    ::platform::menu::visible_menus(host).collect()
}

/// 标题栏平铺的顶层菜单，委托 `platform::menu`。
pub fn bar_menu_definitions(
    host: ::platform::menu::Platform,
) -> Vec<&'static ::platform::menu::Menu> {
    ::platform::menu::bar_menus(host).collect()
}

/// 按标识查找菜单条目，委托 `platform::menu`。
pub fn find_menu_item(
    key: &str,
) -> Option<&'static ::platform::menu::Item> {
    ::platform::menu::find(key)
}

/// 把 GPUI keystroke 转成菜单展示文本，委托 `platform::menu`。
pub fn accelerator_label(keystroke: &str) -> String {
    ::platform::menu::accelerator_label(keystroke)
}
