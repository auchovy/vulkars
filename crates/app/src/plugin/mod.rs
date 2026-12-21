// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 插件宿主、启用状态与生命周期（对应 `packages/desktop/src/main/plugin`）。
//!
//! 这里定义 GUI 插件的贡献接口约定（命令、面板、会话视图、设置页、槽位、
//! 服务器来源）、与主进程通信的 [`Bridge`] 契约，以及宿主注册表
//! [`PluginRegistry`]。真正的插件加载器尚未接入，[`Screen`] 目前只按
//! `Route::Plugin` 渲染占位界面，等待宿主填充真实插件视图。

use std::collections::BTreeMap;
use std::fmt;

use gpui::{
    AnyElement, App, Context, Entity, IntoElement, Render, Subscription, Window,
};
use serde_json::Value;
use ui::theme::Theme;

use crate::navigation::{Navigation, Route};
use crate::runtime::server::ServerHttpBase;

/// 插件 ID 的类型化包装。
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PluginId(String);

impl PluginId {
    /// 由字符串构造插件 ID。
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    /// 插件 ID 文本。
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for PluginId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// 插件在宿主中的生命周期状态，对应 TS `PluginStatus`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PluginStatus {
    /// 正在加载窗口入口与文案。
    Loading,
    /// 已激活，贡献可用。
    Active,
    /// 加载或运行失败。
    Failed,
    /// 被用户或配置禁用。
    Disabled,
}

/// 插件失败发生的阶段。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PluginFailurePhase {
    /// 初始化阶段。
    Setup,
    /// 贡献渲染阶段。
    Render,
}

/// 插件最近一次抛出的错误，对应 TS `PluginFailure`。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginFailure {
    /// 失败阶段。
    pub phase: PluginFailurePhase,
    /// 错误文本。
    pub error: String,
}

/// 插件显式启用状态行，对应 TS `EnableState`。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EnableState {
    /// 插件 ID。
    pub id: String,
    /// 用户保存的设置。
    pub enabled: bool,
}

/// 主进程列出的已安装插件，对应 TS `Installed`。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Installed {
    /// 插件 ID。
    pub id: String,
    /// 是否随应用发布。
    pub builtin: bool,
    /// 用户当前是否启用。
    pub enabled: bool,
    /// 主入口失败原因。
    pub error: Option<String>,
    /// 是否带服务端插件。
    pub server: bool,
    /// 是否同时导出 `./tui`。
    pub tui: bool,
    /// 插件声明的 `os` 是否排除了当前系统；不声明平台时为 `false`。
    pub unsupported: bool,
}

impl Installed {
    /// 构造一个内置插件记录。
    pub fn builtin(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            builtin: true,
            enabled: true,
            error: None,
            server: false,
            tui: false,
            unsupported: false,
        }
    }
}

/// 一个已安装插件在宿主中的条目。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginEntry {
    /// 插件 ID。
    pub id: String,
    /// 安装信息。
    pub installed: Installed,
    /// 当前状态。
    pub status: PluginStatus,
    /// 最近一次失败。
    pub failure: Option<PluginFailure>,
    /// 加载尝试编号。
    pub attempt: u32,
}

impl PluginEntry {
    /// 由安装记录创建一个等待加载的条目。
    pub fn new(installed: Installed) -> Self {
        let id = installed.id.clone();
        let status = if installed.enabled {
            PluginStatus::Loading
        } else {
            PluginStatus::Disabled
        };
        Self {
            id,
            installed,
            status,
            failure: None,
            attempt: 0,
        }
    }
}

/// 解析状态行得到插件是否启用，对应 TS `pluginEnabled`。
///
/// 内置插件始终运行；其他插件遵循其 ID 下的显式状态行，没有状态时启用。
pub fn plugin_enabled(plugin: &Installed, state: &[EnableState]) -> bool {
    if plugin.builtin {
        return true;
    }
    state
        .iter()
        .find(|item| item.id == plugin.id)
        .map(|item| item.enabled)
        .unwrap_or(true)
}

/// 插件是否可以占用该 ID，对应 TS `pluginIdAvailable`。
///
/// `vulkara` 命名空间与任何内置插件 ID 及其父子命名空间都不可占用。
pub fn plugin_id_available(id: &str, builtins: &[Installed]) -> bool {
    let reserved = std::iter::once("vulkara").chain(
        builtins
            .iter()
            .filter(|plugin| plugin.builtin)
            .map(|plugin| plugin.id.as_str()),
    );
    reserved.into_iter().all(|taken| {
        id != taken
            && !id.starts_with(&format!("{taken}."))
            && !taken.starts_with(&format!("{id}."))
    })
}

/// 命令所属的设置分区，对应 TS `Command.section`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommandSection {
    /// 应用级命令。
    General,
    /// 当前会话命令。
    Session,
    /// 视图与标签切换。
    Navigation,
    /// 模型与代理选择。
    Model,
    /// 终端命令。
    Terminal,
    /// 输入框命令。
    Prompt,
}

/// 命令的斜杠命令入口，对应 TS `Command.slash`。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SlashSpec {
    /// 斜杠后的名字。
    pub name: String,
    /// 是否把后续文本作为参数传给 `run`。
    pub arguments: bool,
    /// 插在哪个斜杠命令之后。
    pub after: Option<String>,
}

/// 命令执行结果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommandResult {
    /// 已处理，对应 TS `run` 返回 `void` 或 Promise。
    Completed,
    /// 拒绝该按键、事件继续传递，对应 TS `run` 返回 `false`。
    Declined,
}

/// 命令回调类型。
pub type CommandRun =
    Box<dyn Fn(Option<&str>) -> CommandResult>;

/// 命令面板与快捷键可以触发的一条命令，对应 TS `Command`。
pub struct Command {
    /// 插件内唯一的命令 ID，宿主发布为 `插件.命令`。
    pub id: String,
    /// 命令面板中的标题。
    pub title: String,
    /// 第二行说明。
    pub description: Option<String>,
    /// 额外搜索关键词，空格分隔。
    pub keywords: Option<String>,
    /// 所属分组标题。
    pub group: Option<String>,
    /// 设置 › 快捷键中的分区，缺省为 `General`。
    pub section: Option<CommandSection>,
    /// 默认快捷键，例如 `mod+shift+t`。
    pub bind: Option<String>,
    /// 同时作为输入框斜杠命令。
    pub slash: Option<SlashSpec>,
    /// 是否从命令面板中隐藏。
    pub hidden: bool,
    /// 启用时是否列入建议分组。
    pub suggested: bool,
    /// 面板空查询时是否展示。
    pub featured: bool,
    /// 当前是否可用。
    pub enabled: bool,
    /// 快捷键生效所需焦点所在的 CSS 选择器。
    pub scope: Option<String>,
    /// 文本输入框聚焦时快捷键是否仍然生效。
    pub editable: bool,
    /// 执行回调。
    pub run: CommandRun,
}

impl Command {
    /// 命令在设置 › 快捷键中的分区；未指定时归入 [`CommandSection::General`]。
    pub fn section(&self) -> CommandSection {
        self.section.unwrap_or(CommandSection::General)
    }

    /// 用 ID、标题与回调构造命令，其余字段取默认值。
    pub fn new(
        id: impl Into<String>,
        title: impl Into<String>,
        run: impl Fn(Option<&str>) -> CommandResult + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            description: None,
            keywords: None,
            group: None,
            section: None,
            bind: None,
            slash: None,
            hidden: false,
            suggested: false,
            featured: false,
            enabled: true,
            scope: None,
            editable: false,
            run: Box::new(run),
        }
    }
}

/// 插件视图渲染回调；宿主在渲染时传入窗口与应用上下文。
pub type PluginRenderFn =
    Box<dyn Fn(&mut Window, &mut App) -> AnyElement>;

/// 当前挂载的会话的纯值引用。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MountedSession {
    /// 会话路由键。
    pub key: String,
    /// 会话 ID。
    pub session_id: String,
    /// 会话所属目录。
    pub directory: Option<String>,
}

/// 拥有面板的会话屏幕引用。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionScreenRef {
    /// 屏幕标识。
    pub id: String,
}

/// 面板标签渲染时看到的状态。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PanelLabelState {
    /// 标签是否选中。
    pub active: bool,
    /// 是否为可替换的预览标签。
    pub preview: bool,
    /// 当前路由会话。
    pub session: MountedSession,
}

/// 面板标签渲染回调。
pub type PanelLabelFn =
    Box<dyn Fn(&PanelLabelState) -> AnyElement>;

/// 侧区域标签，对应 TS `PanelTab`。
pub struct PanelTab {
    /// 插件内唯一 ID；宿主键为 `插件:标签`。
    pub id: String,
    /// 无障碍名称，缺省标签时也作为触发器内容。
    pub title: String,
    /// 自定义标签内容。
    pub label: Option<PanelLabelFn>,
    /// 是否固定标签；固定标签不关闭也不拖动。
    pub pinned: bool,
    /// 是否允许拖动排序。
    pub draggable: bool,
    /// 关闭按钮样式。
    pub closable: PanelClosable,
    /// 是否为启动器式瞬态标签。
    pub transient: bool,
    /// 是否参与回退选中。
    pub fallback: bool,
    /// 共享渲染的分组名。
    pub group: Option<String>,
    /// 文件已不存在时显示删除线。
    pub missing: bool,
    /// 列入但不在标签条绘制。
    pub hidden: bool,
    /// 标签展示的工作区文件路径。
    pub file: Option<String>,
    /// 面板本身是否加入 Tab 键焦点顺序。
    pub tabbable: bool,
}

impl PanelTab {
    /// 构造一个普通标签。
    pub fn new(
        id: impl Into<String>,
        title: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            label: None,
            pinned: false,
            draggable: true,
            closable: PanelClosable::Default,
            transient: false,
            fallback: false,
            group: None,
            missing: false,
            hidden: false,
            file: None,
            tabbable: false,
        }
    }
}

/// 关闭按钮样式，对应 TS `PanelTab.closable`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelClosable {
    /// 默认关闭按钮。
    Default,
    /// 紧凑关闭按钮。
    Compact,
    /// 悬停或选中时显示。
    Hover,
    /// 不显示关闭按钮。
    None,
}

/// 面板所在区域。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelRegion {
    /// 会话侧区域标签条。
    Side,
}

/// 面板宽度策略。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PanelWidth {
    /// 指定像素宽度。
    Pixels(f32),
    /// 侧区域最窄宽度。
    Narrow,
}

/// 窄屏视图类型。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MobileViewKind {
    /// 视图切换器标签。
    Tab,
    /// “更多”抽屉条目，替换会话内容。
    Menu,
    /// “更多”抽屉条目，在抽屉中打开并覆盖会话。
    Drawer,
}

/// 面板的窄屏视图，对应 TS `MobileView`。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MobileView {
    /// 切换器或更多菜单中的标题。
    pub title: String,
    /// 排序值。
    pub order: i32,
    /// 提供位置。
    pub kind: MobileViewKind,
    /// 图标名。
    pub icon: Option<String>,
    /// 切换视图后是否保持挂载。
    pub cached: bool,
}

/// 面板渲染时看到的属性，对应 TS `PanelProps`。
pub struct PanelProps {
    /// 当前标签。
    pub tab: PanelTab,
    /// 当前路由会话。
    pub session: MountedSession,
    /// 拥有该面板的会话屏幕。
    pub screen: SessionScreenRef,
}

/// 面板关闭后的“最近关闭”条目，对应 TS `ClosedPanelTab`。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClosedPanelTab {
    /// 行标题；缺省使用标签标题。
    pub title: Option<String>,
    /// 行图标。
    pub icon: Option<String>,
    /// 标题后的弱化说明。
    pub detail: Option<String>,
    /// 恢复标签所需的数据。
    pub data: Option<String>,
}

/// 侧区域面板，对应 TS `Panel`。
pub struct Panel {
    /// 插件内唯一 ID。
    pub id: String,
    /// 渲染区域。
    pub region: PanelRegion,
    /// 打开时是否请求更宽的会话最小宽度。
    pub wide: bool,
    /// 是否占满整个内容区。
    pub full: bool,
    /// 侧区域宽度策略。
    pub width: Option<PanelWidth>,
    /// 标签是否不持久化。
    pub transient: bool,
    /// 规范化存储标签 ID 的回调。
    pub normalize: Option<Box<dyn Fn(&str, &MountedSession) -> String>>,
    /// 窄屏视图。
    pub mobile: Option<MobileView>,
    /// 列举当前面板标签的回调。
    pub list: Option<Box<dyn Fn(&MountedSession, &[String]) -> Vec<PanelTab>>>,
    /// 渲染回调。
    pub render: Option<PluginRenderFn>,
    /// 标签从标签条移除后的回调。
    pub close: Option<Box<dyn Fn(&PanelProps)>>,
    /// 关闭后“最近关闭”条目的描述回调。
    pub closed: Option<Box<dyn Fn(&PanelProps) -> Option<ClosedPanelTab>>>,
    /// 恢复关闭标签的回调。
    pub restore: Option<Box<dyn Fn(&str) -> PanelTab>>,
    /// 选中标签获得焦点时的回调。
    pub focus: Option<Box<dyn Fn(&PanelProps)>>,
    /// 选中标签时的回调。
    pub enter: Option<Box<dyn Fn(&PanelProps)>>,
}

impl Panel {
    /// 构造一个侧区域面板。
    pub fn new(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            region: PanelRegion::Side,
            wide: false,
            full: false,
            width: None,
            transient: false,
            normalize: None,
            mobile: None,
            list: None,
            render: None,
            close: None,
            closed: None,
            restore: None,
            focus: None,
            enter: None,
        }
    }
}

/// 会话视图渲染属性。
pub struct SessionViewProps {
    /// 当前路由会话。
    pub session: MountedSession,
    /// 拥有该视图的会话屏幕。
    pub screen: SessionScreenRef,
    /// 视图当前是否在屏幕上。
    pub visible: Box<dyn Fn() -> bool>,
}

/// 回答页上的插件视图，对应 TS `SessionView`。
pub struct SessionView {
    /// 插件内唯一 ID。
    pub id: String,
    /// 标签名称。
    pub title: String,
    /// 排序值。
    pub order: i32,
    /// 标签提示文本。
    pub tooltip: Option<Box<dyn Fn() -> String>>,
    /// 渲染回调。
    pub render: Option<PluginRenderFn>,
}

/// 设置页搜索条目，对应 TS `SettingEntry`。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingEntry {
    /// 行操作的 `data-action`；与页面 ID 相同表示描述页面本身。
    pub id: String,
    /// 搜索结果中的标题。
    pub title: String,
    /// 第二行说明。
    pub description: Option<String>,
    /// 额外搜索关键词。
    pub keywords: Option<String>,
}

/// 设置页挂载到哪个宿主页面。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsHostPage {
    /// 通用页。
    General,
    /// 服务器页。
    Servers,
    /// 记忆页。
    Memory,
}

/// 设置页分区类型。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsSection {
    /// 通用页的通用分区行。
    General,
}

/// 设置页导航分组。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsGroup {
    /// 关于分组。
    About,
}

/// 插件设置页、分区或行，对应 TS `SettingsPage`。
pub struct SettingsPage {
    /// 设置页标签值。
    pub id: String,
    /// 作为分区加入哪个宿主页面。
    pub page: Option<SettingsHostPage>,
    /// 作为行加入哪个宿主分区。
    pub section: Option<SettingsSection>,
    /// 导航分组。
    pub group: Option<SettingsGroup>,
    /// 导航标题。
    pub title: String,
    /// 导航图标名。
    pub icon: Option<String>,
    /// 搜索元数据。
    pub entries: Vec<SettingEntry>,
    /// 渲染回调。
    pub render: Option<PluginRenderFn>,
}

/// 槽位挂载位置，对应 TS `SlotAt`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlotAt {
    /// 窗口内容底部的全宽条，位于提示之上。
    WindowBottom,
    /// 时间线标题行。
    SessionHeader,
    /// 项目/位置菜单中的条目。
    SessionLocationMenu,
    /// 侧区域标签条末尾的操作区。
    SessionPanelEnd,
}

impl SlotAt {
    /// 与 TS 一致的槽位字符串。
    pub fn as_str(self) -> &'static str {
        match self {
            Self::WindowBottom => "window.bottom",
            Self::SessionHeader => "session.header",
            Self::SessionLocationMenu => "session.location.menu",
            Self::SessionPanelEnd => "session.panel.end",
        }
    }
}

/// 宿主提供的槽位内容，对应 TS `Slot`。
pub struct Slot {
    /// 挂载位置。
    pub at: SlotAt,
    /// 排序值。
    pub order: i32,
    /// 渲染回调。
    pub render: Option<PluginRenderFn>,
}

/// 插件贡献服务器的状态，对应 vkx `ServerState`。
pub type ServerState = crate::runtime::server::PluginEntryState;

/// 服务器最近一次健康检查，对应 vkx `ServerHealth`。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ServerHealth {
    /// 服务器是否应答。
    pub healthy: bool,
    /// 服务器报告的版本。
    pub version: Option<String>,
    /// 版本是否不兼容。
    pub incompatible: bool,
    /// 是否有检查正在进行。
    pub checking: bool,
}

/// 插件服务器行收到的宿主信息，对应 TS `ServerRow`。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerRow {
    /// 宿主键，形如 `插件:条目`。
    pub key: String,
    /// 最近一次健康检查，尚未完成时为 `None`。
    pub health: Option<ServerHealth>,
    /// 是否可以移除。
    pub can_remove: bool,
}

impl ServerRow {
    /// 读取最近一次健康检查。
    pub fn health(&self) -> Option<&ServerHealth> {
        self.health.as_ref()
    }
}

/// 插件贡献的服务器条目，对应 TS `ServerEntry`。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerEntry {
    /// 条目 ID，宿主键为 `插件:条目`。
    pub id: String,
    /// 显示名称。
    pub name: String,
    /// 名称后的短标签，例如 `SSH`。
    pub label: Option<String>,
    /// 当前阶段。
    pub state: ServerState,
    /// 是否列入应用服务器列表；构造时显式填写，通常为 `true`。
    pub listed: bool,
    /// 就绪时的端点。
    pub http: Option<ServerHttpBase>,
}

/// 服务器来源，对应 TS `Server`。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Server {
    /// 启动是否等待该来源就绪。
    pub ready: bool,
    /// 排序值。
    pub order: i32,
    /// 完整清单。
    pub entries: Vec<ServerEntry>,
}

/// 通知选项。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotifyOptions {
    /// 标题。
    pub title: String,
    /// 说明文本。
    pub description: Option<String>,
    /// 通知级别。
    pub variant: NotifyVariant,
    /// 自动消失时长（毫秒）；`None` 使用平台默认值。
    pub duration_ms: Option<u64>,
}

impl NotifyOptions {
    /// 构造一条普通通知。
    pub fn new(
        title: impl Into<String>,
        description: Option<String>,
    ) -> Self {
        Self {
            title: title.into(),
            description,
            variant: NotifyVariant::Info,
            duration_ms: None,
        }
    }
}

/// 通知级别。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotifyVariant {
    /// 普通信息。
    Info,
    /// 成功。
    Success,
    /// 警告。
    Warning,
    /// 错误。
    Error,
}

/// 通知提交结果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotifyResult {
    /// 是否已显示或排队。
    pub shown: bool,
    /// 宿主分配的句柄；未显示时为 `None`。
    pub handle: Option<u64>,
}

/// 打开的对话框句柄。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DialogHandle {
    id: u64,
}

impl DialogHandle {
    /// 句柄 ID。
    pub fn id(&self) -> u64 {
        self.id
    }
}

/// 对话框登记表：由宿主在打开与关闭对话框时维护。
#[derive(Default)]
pub struct Dialogs {
    next_id: u64,
    open: BTreeMap<u64, DialogHandle>,
}

impl Dialogs {
    /// 创建一个空的对话框登记表。
    pub fn new() -> Self {
        Self::default()
    }

    /// 登记一个打开的对话框并返回句柄。
    pub fn open(&mut self) -> DialogHandle {
        self.next_id += 1;
        let handle = DialogHandle { id: self.next_id };
        self.open.insert(handle.id, handle.clone());
        handle
    }

    /// 标记对话框已关闭。
    pub fn close(&mut self, handle: &DialogHandle) {
        self.open.remove(&handle.id);
    }

    /// 对话框是否仍然打开。
    pub fn is_open(&self, handle: &DialogHandle) -> bool {
        self.open.contains_key(&handle.id)
    }

    /// 当前所有打开的对话框句柄。
    pub fn handles(&self) -> Vec<DialogHandle> {
        self.open.values().cloned().collect()
    }
}

/// 嵌入框在窗口中的布局，对应 TS `BridgeLayout`。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BridgeLayout {
    /// 嵌入框是否应显示。
    pub visible: bool,
    /// 窗口像素坐标下的框。
    pub bounds: Option<BridgeBounds>,
    /// 测量时的窗口内容尺寸。
    pub viewport: Option<BridgeViewport>,
    /// 圆角处的背景 RGBA。
    pub background: Option<[u8; 4]>,
    /// 底部圆角半径。
    pub radius: Option<f32>,
    /// 圆角卡片的描边。
    pub border: Option<BridgeBorder>,
}

/// 嵌入框矩形。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BridgeBounds {
    /// 左边缘。
    pub x: f32,
    /// 上边缘。
    pub y: f32,
    /// 宽度。
    pub width: f32,
    /// 高度。
    pub height: f32,
}

/// 窗口内容尺寸。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BridgeViewport {
    /// 内容宽度。
    pub width: f32,
    /// 内容高度。
    pub height: f32,
}

/// 嵌入框描边。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BridgeBorder {
    /// RGBA 颜色。
    pub color: [u8; 4],
    /// 宽度。
    pub width: f32,
}

/// 主进程读取的插件 GUI，对应 TS `BridgePluginGui`。
#[derive(Clone, Debug, PartialEq)]
pub struct BridgePluginGui {
    /// 插件 ID。
    pub id: String,
    /// 打包版本号；变化时窗口重新求值。
    pub revision: String,
    /// CommonJS 代码。
    pub code: String,
    /// 插件选项。
    pub options: Value,
}

/// 主进程运行的插件 GUI 列表。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BridgePluginGuis {
    /// 可在本系统加载的插件 GUI。
    pub plugins: Vec<BridgePluginGui>,
    /// 因与内置插件 ID 冲突而无法加载的插件 ID。
    pub reserved: Vec<String>,
}

/// 主进程发布到窗口的菜单项。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BridgeMenubarItem {
    /// 所在菜单。
    pub menu: String,
    /// `${plugin}.${id}`。
    pub id: String,
    /// 显示文本。
    pub label: String,
    /// 排在其后的条目 ID。
    pub after: Option<String>,
    /// 当前是否可用。
    pub enabled: bool,
}

/// 主进程推送到窗口的消息，对应 TS `BridgeMessage`。
#[derive(Clone, Debug, PartialEq)]
pub enum BridgeMessage {
    /// 某个 Ipc 的新状态。
    State {
        /// Ipc ID。
        ipc: String,
        /// 编码后的状态。
        state: Value,
    },
    /// 某个 Ipc 的事件。
    Event {
        /// Ipc ID。
        ipc: String,
        /// 事件名。
        name: String,
        /// 编码后的数据。
        data: Value,
    },
    /// 某个 Ipc 的提供者上线或下线。
    Available {
        /// Ipc ID。
        ipc: String,
        /// 当前是否可用。
        available: bool,
    },
    /// 已安装插件列表变化。
    Installed {
        /// 新列表。
        list: Vec<Installed>,
    },
    /// 窗口焦点变化。
    Focus {
        /// 窗口当前是否聚焦。
        focused: bool,
    },
    /// 插件 GUI 列表变化。
    PluginGuis(BridgePluginGuis),
    /// 原生菜单的插件项变化。
    MenubarItems {
        /// 新条目列表。
        items: Vec<BridgeMenubarItem>,
    },
}

/// 一次 Ipc 调用请求。
#[derive(Clone, Debug, PartialEq)]
pub struct BridgeCallInput {
    /// Ipc ID。
    pub ipc: String,
    /// 方法名。
    pub method: String,
    /// 编码后的输入。
    pub input: Value,
}

/// 订阅 Ipc 后的初始状态。
#[derive(Clone, Debug, PartialEq)]
pub struct BridgeSubscription {
    /// 提供者是否可用。
    pub available: bool,
    /// 编码后的状态。
    pub state: Option<Value>,
}

/// 告诉主进程的服务器端点。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BridgeServerEndpoint {
    /// 服务器 ID。
    pub id: String,
    /// 基础 URL。
    pub url: String,
    /// HTTP Basic 密码。
    pub password: Option<String>,
}

/// 插件桥错误。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PluginHostError {
    /// 未知插件 ID。
    UnknownPlugin(String),
    /// 插件 ID 被占用。
    ReservedId(String),
    /// 与主进程通信失败。
    Bridge(String),
    /// 当前平台没有插件桥。
    Unavailable,
}

impl fmt::Display for PluginHostError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownPlugin(id) => write!(f, "未知插件：{id}"),
            Self::ReservedId(id) => write!(f, "插件 ID 已被占用：{id}"),
            Self::Bridge(message) => write!(f, "插件桥调用失败：{message}"),
            Self::Unavailable => f.write_str("当前平台没有插件桥"),
        }
    }
}

impl std::error::Error for PluginHostError {}

/// 插件管理器，对应 TS `Bridge.manager`。
pub trait BridgeManager {
    /// 预加载阶段给出的启用状态行；未知时为 `None`。
    fn initial(&self) -> Option<Vec<EnableState>>;
    /// 列出已安装插件。
    fn list(&self) -> Result<Vec<Installed>, PluginHostError>;
    /// 启用插件。
    fn enable(&self, id: &str) -> Result<(), PluginHostError>;
    /// 禁用插件。
    fn disable(&self, id: &str) -> Result<(), PluginHostError>;
    /// 重新加载插件主入口。
    fn reload(&self, id: &str) -> Result<(), PluginHostError>;
}

/// 桌面预加载暴露给渲染进程宿主的插件桥，对应 TS `Bridge`。
///
/// 方法均为同步占位契约；真实 IPC 是异步的，接线时由上层驱动执行器
/// 包装成异步调用。
pub trait Bridge {
    /// 应用是否以打包形式运行。
    fn packaged(&self) -> bool;
    /// 调用一个 Ipc 方法。
    fn call(
        &self,
        input: &BridgeCallInput,
    ) -> Result<Value, PluginHostError>;
    /// 订阅一个 Ipc 的状态。
    fn subscribe(
        &self,
        ipc: &str,
    ) -> Result<BridgeSubscription, PluginHostError>;
    /// 监听主进程推送，返回监听句柄。
    fn on(
        &self,
        listener: Box<dyn Fn(&BridgeMessage)>,
    ) -> Result<u64, PluginHostError>;
    /// 布局或隐藏嵌入框。
    fn embed(&self, id: &str, layout: Option<&BridgeLayout>);
    /// 截取嵌入框的一帧 JPEG。
    fn capture(
        &self,
        id: &str,
    ) -> Result<Option<Vec<u8>>, PluginHostError>;
    /// 触发原生菜单里的插件项。
    fn run_menubar_item(&self, id: &str);
    /// 上报当前服务器端点。
    fn configure(&self, servers: &[BridgeServerEndpoint]);
    /// 读取主进程运行的插件 GUI。
    fn plugin_guis(&self) -> Result<BridgePluginGuis, PluginHostError>;
    /// 插件管理器；未接线时为 `None`。
    fn manager(&self) -> Option<&dyn BridgeManager> {
        None
    }
}

/// 插件宿主注册表接口：登记安装信息、贡献、启用状态与失败。
pub trait PluginHost {
    /// 登记或替换一个插件条目。
    fn register(&mut self, entry: PluginEntry);
    /// 更新插件状态。
    fn set_status(&mut self, id: &str, status: PluginStatus);
    /// 记录插件失败。
    fn record_failure(&mut self, id: &str, failure: PluginFailure);
    /// 启用或禁用插件。
    fn set_enabled(
        &mut self,
        id: &str,
        enabled: bool,
    ) -> Result<(), PluginHostError>;
    /// 读取插件是否启用。
    fn is_enabled(&self, id: &str) -> bool;
    /// 已安装插件快照。
    fn installed(&self) -> Vec<Installed>;
    /// 读取插件条目。
    fn entry(&self, id: &str) -> Option<&PluginEntry>;
    /// 登记某个插件的命令贡献。
    fn add_command(&mut self, plugin: &str, command: Command);
    /// 登记某个插件的面板贡献。
    fn add_panel(&mut self, plugin: &str, panel: Panel);
    /// 登记某个插件的会话视图贡献。
    fn add_session_view(&mut self, plugin: &str, view: SessionView);
    /// 登记某个插件的设置页贡献。
    fn add_settings_page(&mut self, plugin: &str, page: SettingsPage);
    /// 登记某个插件的槽位贡献。
    fn add_slot(&mut self, plugin: &str, slot: Slot);
    /// 登记某个插件的服务器来源贡献。
    fn add_server(&mut self, plugin: &str, server: Server);
    /// 当前激活插件的命令。
    fn commands(&self) -> Vec<&Command>;
    /// 当前激活插件的面板。
    fn panels(&self) -> Vec<&Panel>;
    /// 当前激活插件的会话视图。
    fn session_views(&self) -> Vec<&SessionView>;
    /// 当前激活插件的设置页。
    fn settings_pages(&self) -> Vec<&SettingsPage>;
    /// 当前激活插件的槽位。
    fn slots(&self) -> Vec<&Slot>;
    /// 当前激活插件的服务器来源。
    fn servers(&self) -> Vec<&Server>;
}

/// 默认的内存插件注册表；插件加载器接线后向它登记贡献。
#[derive(Default)]
pub struct PluginRegistry {
    entries: BTreeMap<String, PluginEntry>,
    commands: Vec<(String, Command)>,
    panels: Vec<(String, Panel)>,
    session_views: Vec<(String, SessionView)>,
    settings_pages: Vec<(String, SettingsPage)>,
    slots: Vec<(String, Slot)>,
    servers: Vec<(String, Server)>,
}

impl PluginRegistry {
    /// 创建一个空注册表。
    pub fn new() -> Self {
        Self::default()
    }

    /// 注册内置插件列表；`vulkara` 命名空间始终保留。
    pub fn register_builtins(&mut self, builtins: Vec<Installed>) {
        for plugin in builtins {
            self.register(PluginEntry::new(plugin));
        }
    }

    fn active(&self, id: &str) -> bool {
        self.entries
            .get(id)
            .is_some_and(|entry| entry.status == PluginStatus::Active)
    }
}

impl PluginHost for PluginRegistry {
    fn register(&mut self, entry: PluginEntry) {
        self.entries.insert(entry.id.clone(), entry);
    }

    fn set_status(&mut self, id: &str, status: PluginStatus) {
        if let Some(entry) = self.entries.get_mut(id) {
            entry.status = status;
            if status != PluginStatus::Failed {
                entry.failure = None;
            }
        }
    }

    fn record_failure(&mut self, id: &str, failure: PluginFailure) {
        if let Some(entry) = self.entries.get_mut(id) {
            entry.failure = Some(failure);
            entry.status = PluginStatus::Failed;
        }
    }

    fn set_enabled(
        &mut self,
        id: &str,
        enabled: bool,
    ) -> Result<(), PluginHostError> {
        let Some(entry) = self.entries.get_mut(id) else {
            return Err(PluginHostError::UnknownPlugin(id.to_owned()));
        };
        if entry.installed.builtin && !enabled {
            return Ok(());
        }
        entry.installed.enabled = enabled;
        entry.status = if enabled {
            PluginStatus::Loading
        } else {
            PluginStatus::Disabled
        };
        Ok(())
    }

    fn is_enabled(&self, id: &str) -> bool {
        self.entries
            .get(id)
            .is_some_and(|entry| entry.installed.enabled)
    }

    fn installed(&self) -> Vec<Installed> {
        self.entries
            .values()
            .map(|entry| entry.installed.clone())
            .collect()
    }

    fn entry(&self, id: &str) -> Option<&PluginEntry> {
        self.entries.get(id)
    }

    fn add_command(&mut self, plugin: &str, command: Command) {
        self.commands.push((plugin.to_owned(), command));
    }

    fn add_panel(&mut self, plugin: &str, panel: Panel) {
        self.panels.push((plugin.to_owned(), panel));
    }

    fn add_session_view(&mut self, plugin: &str, view: SessionView) {
        self.session_views.push((plugin.to_owned(), view));
    }

    fn add_settings_page(&mut self, plugin: &str, page: SettingsPage) {
        self.settings_pages.push((plugin.to_owned(), page));
    }

    fn add_slot(&mut self, plugin: &str, slot: Slot) {
        self.slots.push((plugin.to_owned(), slot));
    }

    fn add_server(&mut self, plugin: &str, server: Server) {
        self.servers.push((plugin.to_owned(), server));
    }

    fn commands(&self) -> Vec<&Command> {
        self.commands
            .iter()
            .filter(|(plugin, _)| self.active(plugin))
            .map(|(_, command)| command)
            .collect()
    }

    fn panels(&self) -> Vec<&Panel> {
        self.panels
            .iter()
            .filter(|(plugin, _)| self.active(plugin))
            .map(|(_, panel)| panel)
            .collect()
    }

    fn session_views(&self) -> Vec<&SessionView> {
        self.session_views
            .iter()
            .filter(|(plugin, _)| self.active(plugin))
            .map(|(_, view)| view)
            .collect()
    }

    fn settings_pages(&self) -> Vec<&SettingsPage> {
        self.settings_pages
            .iter()
            .filter(|(plugin, _)| self.active(plugin))
            .map(|(_, page)| page)
            .collect()
    }

    fn slots(&self) -> Vec<&Slot> {
        self.slots
            .iter()
            .filter(|(plugin, _)| self.active(plugin))
            .map(|(_, slot)| slot)
            .collect()
    }

    fn servers(&self) -> Vec<&Server> {
        self.servers
            .iter()
            .filter(|(plugin, _)| self.active(plugin))
            .map(|(_, server)| server)
            .collect()
    }
}

/// 插件路由屏幕：按 `Route::Plugin` 显示插件视图的占位界面。
///
/// 宿主接入真实插件渲染后，这里改为向 [`PluginHost`] 查询已激活插件贡献
/// 的视图；当前只保证路由切换时正确刷新。
pub struct Screen {
    navigation: Entity<Navigation>,
    _navigation_sub: Subscription,
}

impl Screen {
    /// 创建插件屏幕并观察导航变化。
    pub fn new(
        cx: &mut Context<Self>,
        navigation: Entity<Navigation>,
    ) -> Self {
        let subscription = cx.observe(&navigation, |_, _, cx| cx.notify());
        Self {
            navigation,
            _navigation_sub: subscription,
        }
    }
}

impl Render for Screen {
    fn render(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = Theme::from_appearance(window.appearance());
        let target = match self.navigation.read(cx).route() {
            Route::Plugin { plugin, surface } => {
                Some((plugin.clone(), surface.clone()))
            }
            _ => None,
        };
        let (title, detail) = match target {
            Some((plugin, surface)) => (
                "插件视图".to_owned(),
                format!("插件 {plugin} · 界面 {surface}"),
            ),
            None => (
                "插件视图".to_owned(),
                "当前路由没有插件界面".to_owned(),
            ),
        };
        ui::plugin::placeholder(&theme, &title, &detail)
    }
}
