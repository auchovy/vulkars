// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 语言与桌面原生文案（对应 `packages/app/src/runtime/i18n`）。
//!
//! 界面默认使用简体中文；这里收口启动语言检测、已保存语言的解析、
//! 桌面原生文案的中英文表，以及 `platform::menu` 菜单标签的本地化。
//! 业务界面的中文文案不经过这里，仍由各功能域直接编写。

use std::collections::BTreeMap;
use std::fmt;

use platform::menu::{Item, Menu};
use serde::{Deserialize, Serialize};

/// 支持的语言；顺序与 TS `DESKTOP_NATIVE_LOCALES` 一致。
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "lowercase")]
pub enum Locale {
    /// 英文。
    En,
    /// 简体中文，产品默认语言。
    Zh,
}

/// 受支持的桌面原生语言列表，对应 `DESKTOP_NATIVE_LOCALES`。
pub const DESKTOP_NATIVE_LOCALES: [Locale; 2] = [Locale::En, Locale::Zh];

impl Locale {
    /// 语言代码，用于持久化与诊断。
    pub const fn code(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::Zh => "zh",
        }
    }

    /// BCP 47 标签，对应 `DESKTOP_NATIVE_LOCALE_TAGS`。
    pub const fn tag(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::Zh => "zh-Hans",
        }
    }

    /// 语言选择器里显示的名称，对应 `DESKTOP_NATIVE_LABELS`。
    pub const fn label(self) -> &'static str {
        match self {
            Self::En => "English",
            Self::Zh => "简体中文",
        }
    }
}

impl Default for Locale {
    /// 没有保存过语言时使用简体中文。
    fn default() -> Self {
        Self::Zh
    }
}

/// 产品默认语言：中文是产品的第一语言，只有系统首选语言是英文时才切到英文。
pub const fn default_locale() -> Locale {
    Locale::Zh
}

/// 按偏好语言检测界面语言（对应 TS `detectLocale`）。
///
/// 只检查首选语言：它以 `en` 或 `en-` 开头时使用英文，
/// 其余情况（包括空列表）都使用简体中文。
pub fn detect_locale(languages: &[String]) -> Locale {
    let Some(first) = languages.first() else {
        return Locale::Zh;
    };
    let first = first.to_lowercase();
    if first == "en" || first.starts_with("en-") {
        Locale::En
    } else {
        Locale::Zh
    }
}

/// 检测桌面原生文案使用的语言（对应 TS `detectDesktopNativeLocale`）。
///
/// 按顺序取第一个可识别的受支持语言，都识别不了时回退英文。
pub fn detect_desktop_native_locale(languages: &[String]) -> Locale {
    for language in languages {
        if let Some(locale) = primary_locale(language) {
            return locale;
        }
    }
    Locale::En
}

/// 解析语言标签的主语言子标签；无效标签或不受支持的语言返回 `None`。
fn primary_locale(value: &str) -> Option<Locale> {
    let tag = value.trim();
    if tag.is_empty() || !tag.is_ascii() {
        return None;
    }
    let mut parts = tag.split(['-', '_']);
    let primary = parts.next()?.to_ascii_lowercase();
    if !parts.all(valid_subtag) {
        return None;
    }
    match primary.as_str() {
        "zh" => Some(Locale::Zh),
        "en" => Some(Locale::En),
        _ => None,
    }
}

/// 是否为合法的语言子标签（字母或数字，长度为 1 到 8）。
fn valid_subtag(part: &str) -> bool {
    (1..=8).contains(&part.len())
        && part.bytes().all(|byte| byte.is_ascii_alphanumeric())
}

/// 规范化已保存的语言值（对应 TS `normalizeLocale`）：未知值回退英文。
pub fn normalize_locale(value: &str) -> Locale {
    match value {
        "zh" => Locale::Zh,
        "en" => Locale::En,
        _ => Locale::En,
    }
}

/// 读取 `vulkara.global.dat:language` 保存的 JSON（`{"locale":"zh"}`）。
///
/// 不是合法 JSON 对象、缺少 `locale` 或类型不对时返回 `None`。
pub fn read_stored_locale(raw: Option<&str>) -> Option<Locale> {
    let value: serde_json::Value = serde_json::from_str(raw?).ok()?;
    let locale = value.as_object()?.get("locale")?.as_str()?;
    Some(normalize_locale(locale))
}

/// 启动语言：已保存的选择优先，否则取偏好检测结果。
pub fn detect_startup_locale(
    stored: Option<Locale>,
    languages: &[String],
) -> Locale {
    stored.unwrap_or_else(|| detect_locale(languages))
}

/// 替换模板里的 `{{name}}` 占位符（对应 `formatDesktopNativeMessage`）。
///
/// 未提供值的占位符保持原样，便于界面直接暴露缺失的参数。
pub fn format_native_message(
    template: &str,
    params: &[(&str, &str)],
) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let Some(end) = after.find("}}") else {
            out.push_str(&rest[start..]);
            return out;
        };
        let key = &after[..end];
        let value = if key.is_empty()
            || key.contains('{')
            || key.contains('}')
        {
            None
        } else {
            params
                .iter()
                .find(|(name, _)| *name == key)
                .map(|(_, value)| *value)
        };
        match value {
            Some(value) => out.push_str(value),
            None => out.push_str(&rest[start..start + 2 + end + 2]),
        }
        rest = &after[end + 2..];
    }
    out.push_str(rest);
    out
}

/// 发往桌面原生层的本地化文案包（对应 TS `DesktopNativeBundle`）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct DesktopNativeBundle {
    /// 文案包使用的语言。
    pub locale: Locale,
    /// 键到文案的完整映射。
    pub messages: BTreeMap<String, String>,
}

/// 校验经 IPC 传入的文案包时发现的问题。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DesktopNativeBundleError {
    /// 文本不是合法的 JSON。
    InvalidJson,
    /// 顶层字段、语言值或文案类型不符合契约。
    InvalidShape,
    /// 缺少或多出了原生文案键。
    KeyMismatch,
    /// 序列化后的 JSON 超过 64 KiB 上限。
    TooLarge,
}

impl fmt::Display for DesktopNativeBundleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidJson => f.write_str("桌面原生文案包不是合法的 JSON"),
            Self::InvalidShape => {
                f.write_str("桌面原生文案包缺少字段或字段类型错误")
            }
            Self::KeyMismatch => f.write_str("桌面原生文案包的键集合不完整"),
            Self::TooLarge => f.write_str("桌面原生文案包超过 64 KiB 上限"),
        }
    }
}

impl std::error::Error for DesktopNativeBundleError {}

/// 单个文案包允许的最大 JSON 字节数，对应 `DESKTOP_NATIVE_MAX_PAYLOAD_BYTES`。
pub const DESKTOP_NATIVE_MAX_PAYLOAD_BYTES: usize = 64 * 1024;

/// 全部桌面原生文案键，对应 `DESKTOP_NATIVE_KEYS`。
pub fn desktop_native_keys() -> Vec<&'static str> {
    DESKTOP_NATIVE_ENGLISH
        .iter()
        .map(|(key, _)| *key)
        .collect()
}

/// 用内置翻译为某个语言组装完整的桌面原生文案包。
pub fn desktop_native_bundle(locale: Locale) -> DesktopNativeBundle {
    let messages = desktop_native_messages(locale)
        .iter()
        .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
        .collect();
    DesktopNativeBundle { locale, messages }
}

/// 校验一个 JSON 文案包（对应 TS `parseDesktopNativeBundle`）。
///
/// 要求语言受支持、顶层只有 `locale` 与 `messages`、键集合与
/// [`desktop_native_keys`] 完全一致、所有文案都是字符串，
/// 且序列化后的 JSON 不超过 [`DESKTOP_NATIVE_MAX_PAYLOAD_BYTES`]。
pub fn parse_desktop_native_bundle(
    raw: &str,
) -> Result<DesktopNativeBundle, DesktopNativeBundleError> {
    let value: serde_json::Value =
        serde_json::from_str(raw).map_err(|_| {
            DesktopNativeBundleError::InvalidJson
        })?;
    let object =
        value.as_object().ok_or(DesktopNativeBundleError::InvalidShape)?;
    if object.len() != 2
        || !object.contains_key("locale")
        || !object.contains_key("messages")
    {
        return Err(DesktopNativeBundleError::InvalidShape);
    }
    let locale_value = object
        .get("locale")
        .and_then(serde_json::Value::as_str)
        .ok_or(DesktopNativeBundleError::InvalidShape)?;
    let locale = match locale_value {
        "en" => Locale::En,
        "zh" => Locale::Zh,
        _ => return Err(DesktopNativeBundleError::InvalidShape),
    };
    let messages_object = object
        .get("messages")
        .and_then(serde_json::Value::as_object)
        .ok_or(DesktopNativeBundleError::InvalidShape)?;
    let keys = desktop_native_keys();
    if messages_object.len() != keys.len()
        || !keys.iter().all(|key| messages_object.contains_key(*key))
    {
        return Err(DesktopNativeBundleError::KeyMismatch);
    }
    let mut messages = BTreeMap::new();
    for (key, value) in messages_object {
        let text = value
            .as_str()
            .ok_or(DesktopNativeBundleError::InvalidShape)?;
        messages.insert(key.clone(), text.to_owned());
    }
    let bundle = DesktopNativeBundle { locale, messages };
    let size = serde_json::to_vec(&bundle)
        .map_err(|_| DesktopNativeBundleError::InvalidShape)?
        .len();
    if size > DESKTOP_NATIVE_MAX_PAYLOAD_BYTES {
        return Err(DesktopNativeBundleError::TooLarge);
    }
    Ok(bundle)
}

/// 某个语言的完整桌面原生文案表。
pub fn desktop_native_messages(
    locale: Locale,
) -> &'static [(&'static str, &'static str)] {
    match locale {
        Locale::En => DESKTOP_NATIVE_ENGLISH,
        Locale::Zh => DESKTOP_NATIVE_CHINESE,
    }
}

/// 取某条桌面原生文案；先查目标语言，再回退英文，键不存在时返回 `None`。
pub fn desktop_native_message(
    locale: Locale,
    key: &str,
) -> Option<&'static str> {
    lookup(desktop_native_messages(locale), key)
        .or_else(|| lookup(DESKTOP_NATIVE_ENGLISH, key))
}

fn lookup(
    table: &[(&'static str, &'static str)],
    key: &str,
) -> Option<&'static str> {
    table
        .iter()
        .find(|(name, _)| *name == key)
        .map(|(_, value)| *value)
}

/// 顶层菜单 id 到 `desktop.menu.*` 键的映射。
const MENU_LABEL_KEYS: &[(&str, &str)] = &[
    ("app", "desktop.menu.app"),
    ("file", "desktop.menu.file"),
    ("edit", "desktop.menu.edit"),
    ("view", "desktop.menu.view"),
    ("go", "desktop.menu.go"),
    ("window", "desktop.menu.window"),
    ("help", "desktop.menu.help"),
];

/// 菜单条目键到 `desktop.menu.*` 键的映射。
const MENU_ITEM_KEYS: &[(&str, &str)] = &[
    ("tab.new", "desktop.menu.newSession"),
    ("settings.open", "desktop.menu.settings"),
    ("window.new", "desktop.menu.newWindow"),
    ("window.close", "desktop.menu.closeWindow"),
    ("window.minimize", "desktop.menu.minimize"),
    ("window.toggleMaximize", "desktop.menu.maximize"),
    ("edit.undo", "desktop.menu.undo"),
    ("edit.redo", "desktop.menu.redo"),
    ("edit.cut", "desktop.menu.cut"),
    ("edit.copy", "desktop.menu.copy"),
    ("edit.paste", "desktop.menu.paste"),
    ("edit.delete", "desktop.menu.delete"),
    ("edit.selectAll", "desktop.menu.selectAll"),
    ("sidebar.toggle", "desktop.menu.toggleSidebar"),
    ("terminal.toggle", "desktop.menu.toggleTerminal"),
    ("view.reload", "desktop.menu.reload"),
    ("view.toggleDevTools", "desktop.menu.toggleDeveloperTools"),
    ("perfMonitor.toggle", "desktop.menu.perfMonitor"),
    ("view.resetZoom", "desktop.menu.actualSize"),
    ("view.zoomIn", "desktop.menu.zoomIn"),
    ("view.zoomOut", "desktop.menu.zoomOut"),
    ("view.toggleFullscreen", "desktop.menu.toggleFullScreen"),
    ("common.goBack", "desktop.menu.back"),
    ("common.goForward", "desktop.menu.forward"),
    ("session.previous", "desktop.menu.previousSession"),
    ("session.next", "desktop.menu.nextSession"),
    ("app.relaunch", "desktop.menu.restart"),
    ("logs.export", "desktop.menu.exportLogs"),
    ("help.documentation", "desktop.menu.documentation"),
    ("help.supportForum", "desktop.menu.supportForum"),
    ("help.shareFeedback", "desktop.menu.shareFeedback"),
    ("help.reportBug", "desktop.menu.reportBug"),
];

/// 只有角色、没有 `desktop.menu.*` 键的菜单项在英文下的系统文案。
const ENGLISH_ROLE_LABELS: &[(&str, &str)] = &[
    ("about", "About Vulkara"),
    ("hide", "Hide Vulkara"),
    ("hideOthers", "Hide Others"),
    ("unhide", "Show All"),
    ("quit", "Quit Vulkara"),
];

/// 顶层菜单在当前语言下的标签。
///
/// 中文直接取 [`platform::menu`] 里的中文标签；英文按菜单 id 查原生文案表。
pub fn menu_label(locale: Locale, menu: &Menu) -> &'static str {
    match locale {
        Locale::Zh => menu.label,
        Locale::En => MENU_LABEL_KEYS
            .iter()
            .find(|(id, _)| *id == menu.id)
            .and_then(|(_, key)| desktop_native_message(Locale::En, key))
            .unwrap_or(menu.label),
    }
}

/// 菜单条目在当前语言下的标签。
///
/// `menu_id` 用于区分同一个条目键在不同菜单里的含义
/// （例如 `view.reload` 在应用菜单里是“重新加载 Webview”）。
pub fn menu_item_label(
    locale: Locale,
    menu_id: &str,
    item: &Item,
) -> &'static str {
    match locale {
        Locale::Zh => item.label,
        Locale::En => english_menu_item_label(menu_id, item),
    }
}

fn english_menu_item_label(menu_id: &str, item: &Item) -> &'static str {
    if menu_id == "app" && item.key == "view.reload" {
        if let Some(label) =
            desktop_native_message(Locale::En, "desktop.menu.reloadWebview")
        {
            return label;
        }
    }
    if let Some(label) = lookup(MENU_ITEM_KEYS, item.key)
        .and_then(|key| desktop_native_message(Locale::En, key))
    {
        return label;
    }
    lookup(ENGLISH_ROLE_LABELS, item.key).unwrap_or(item.label)
}

/// 英文桌面原生文案，键与 `packages/app/src/runtime/i18n/desktop-native.ts` 一致。
static DESKTOP_NATIVE_ENGLISH: &[(&str, &str)] = &[
    ("desktop.microphoneUsage", "Vulkara uses your microphone for voice calls."),
    (
        "desktop.documentsFolderUsage",
        "Vulkara uses files in your Documents folder for projects you open and commands you run there.",
    ),
    (
        "desktop.desktopFolderUsage",
        "Vulkara uses files on your Desktop for projects you open and commands you run there.",
    ),
    (
        "desktop.downloadsFolderUsage",
        "Vulkara uses files in your Downloads folder for projects you open and commands you run there.",
    ),
    (
        "desktop.networkVolumesUsage",
        "Vulkara uses files on network volumes for projects you open and commands you run there.",
    ),
    (
        "desktop.removableVolumesUsage",
        "Vulkara uses files on removable volumes for projects you open and commands you run there.",
    ),
    ("desktop.menu.app", "Vulkara"),
    ("desktop.menu.file", "File"),
    ("desktop.menu.edit", "Edit"),
    ("desktop.menu.view", "View"),
    ("desktop.menu.go", "Go"),
    ("desktop.menu.window", "Window"),
    ("desktop.menu.help", "Help"),
    ("desktop.menu.settings", "Settings"),
    ("desktop.menu.reloadWebview", "Reload Webview"),
    ("desktop.menu.restart", "Restart"),
    ("desktop.menu.exportLogs", "Export Logs…"),
    ("desktop.menu.newSession", "New Session"),
    ("desktop.menu.openProject", "Open Project…"),
    ("desktop.menu.newWindow", "New Window"),
    ("desktop.menu.closeWindow", "Close Window"),
    ("desktop.menu.undo", "Undo"),
    ("desktop.menu.redo", "Redo"),
    ("desktop.menu.cut", "Cut"),
    ("desktop.menu.copy", "Copy"),
    ("desktop.menu.paste", "Paste"),
    ("desktop.menu.delete", "Delete"),
    ("desktop.menu.selectAll", "Select All"),
    ("desktop.menu.toggleSidebar", "Toggle Sidebar"),
    ("desktop.menu.toggleTerminal", "Toggle Terminal"),
    ("desktop.menu.toggleFileTree", "Toggle File Tree"),
    ("desktop.menu.reload", "Reload"),
    ("desktop.menu.toggleDeveloperTools", "Toggle Developer Tools"),
    ("desktop.menu.perfMonitor", "Performance Monitor"),
    ("desktop.menu.actualSize", "Actual Size"),
    ("desktop.menu.zoomIn", "Zoom In"),
    ("desktop.menu.zoomOut", "Zoom Out"),
    ("desktop.menu.toggleFullScreen", "Toggle Full Screen"),
    ("desktop.menu.back", "Back"),
    ("desktop.menu.forward", "Forward"),
    ("desktop.menu.previousSession", "Previous Session"),
    ("desktop.menu.nextSession", "Next Session"),
    ("desktop.menu.previousProject", "Previous Project"),
    ("desktop.menu.nextProject", "Next Project"),
    ("desktop.menu.minimize", "Minimize"),
    ("desktop.menu.maximize", "Maximize"),
    ("desktop.menu.documentation", "Vulkara Documentation"),
    ("desktop.menu.supportForum", "Support Forum"),
    ("desktop.menu.shareFeedback", "Share Feedback"),
    ("desktop.menu.reportBug", "Report a Bug"),
    ("desktop.menu.ariaLabel", "Vulkara menu"),
    ("desktop.recovery.action.relaunch", "Relaunch"),
    ("desktop.recovery.action.exportLogs", "Export Logs"),
    ("desktop.recovery.action.keepWaiting", "Keep Waiting"),
    ("desktop.recovery.action.quit", "Quit"),
    ("desktop.recovery.loadFailed", "Vulkara failed to load"),
    (
        "desktop.recovery.terminated",
        "Vulkara window terminated unexpectedly",
    ),
    ("desktop.recovery.unresponsive", "Vulkara is not responding"),
    (
        "desktop.recovery.unresponsive.detail",
        "You can relaunch the app, open the logs, or keep waiting.",
    ),
    (
        "desktop.recovery.loadFailed.detail",
        "Window: {{window}}\nURL: {{url}}\nError: {{code}} {{description}}",
    ),
    (
        "desktop.recovery.terminated.detail",
        "Window: {{window}}\nReason: {{reason}}\nCode: {{code}}",
    ),
    ("desktop.recovery.unknown", "<unknown>"),
    ("desktop.dialog.chooseFolder", "Choose a folder"),
    ("desktop.dialog.chooseFile", "Choose a file"),
    ("desktop.dialog.chooseSources", "Choose folders or files"),
    ("desktop.dialog.saveFile", "Save file"),
    ("desktop.dialog.files", "Files"),
    ("desktop.onboarding.defaultProject", "Default Project"),
    (
        "desktop.picker.error.notSelected",
        "File was not selected by the picker",
    ),
    (
        "desktop.picker.error.sizeLimit",
        "Selected attachments exceed the {{limit}} MB limit",
    ),
    ("desktop.contextMenu.spellcheck", "Spellcheck"),
    ("desktop.contextMenu.spellcheckLanguages", "Spellcheck Languages"),
    ("desktop.tray.tooltip", "Vulkara"),
    ("desktop.tray.show", "Show Window"),
    ("desktop.tray.quit", "Quit"),
];

/// 中文桌面原生文案，优先取自 `packages/app/src/runtime/i18n/zh.ts`；
/// 该文件尚未收录的权限说明与文件夹用途按英文原意补齐。
static DESKTOP_NATIVE_CHINESE: &[(&str, &str)] = &[
    ("desktop.microphoneUsage", "Vulkara 会将麦克风用于语音通话。"),
    (
        "desktop.documentsFolderUsage",
        "Vulkara 会使用“文稿”文件夹中的文件，用于在其中打开的项目和运行的命令。",
    ),
    (
        "desktop.desktopFolderUsage",
        "Vulkara 会使用桌面上的文件，用于在其中打开的项目和运行的命令。",
    ),
    (
        "desktop.downloadsFolderUsage",
        "Vulkara 会使用“下载”文件夹中的文件，用于在其中打开的项目和运行的命令。",
    ),
    (
        "desktop.networkVolumesUsage",
        "Vulkara 会使用网络卷上的文件，用于在其中打开的项目和运行的命令。",
    ),
    (
        "desktop.removableVolumesUsage",
        "Vulkara 会使用可移动卷上的文件，用于在其中打开的项目和运行的命令。",
    ),
    ("desktop.menu.app", "Vulkara"),
    ("desktop.menu.file", "文件"),
    ("desktop.menu.edit", "编辑"),
    ("desktop.menu.view", "视图"),
    ("desktop.menu.go", "转到"),
    ("desktop.menu.window", "窗口"),
    ("desktop.menu.help", "帮助"),
    ("desktop.menu.settings", "设置"),
    ("desktop.menu.reloadWebview", "重新加载 Webview"),
    ("desktop.menu.restart", "重启"),
    ("desktop.menu.exportLogs", "导出日志…"),
    ("desktop.menu.newSession", "新建会话"),
    ("desktop.menu.openProject", "打开项目…"),
    ("desktop.menu.newWindow", "新建窗口"),
    ("desktop.menu.closeWindow", "关闭窗口"),
    ("desktop.menu.undo", "撤销"),
    ("desktop.menu.redo", "重做"),
    ("desktop.menu.cut", "剪切"),
    ("desktop.menu.copy", "复制"),
    ("desktop.menu.paste", "粘贴"),
    ("desktop.menu.delete", "删除"),
    ("desktop.menu.selectAll", "全选"),
    ("desktop.menu.toggleSidebar", "切换侧边栏"),
    ("desktop.menu.toggleTerminal", "切换终端"),
    ("desktop.menu.toggleFileTree", "切换文件树"),
    ("desktop.menu.reload", "重新加载"),
    ("desktop.menu.toggleDeveloperTools", "切换开发人员工具"),
    ("desktop.menu.perfMonitor", "性能分析"),
    ("desktop.menu.actualSize", "默认大小"),
    ("desktop.menu.zoomIn", "放大"),
    ("desktop.menu.zoomOut", "缩小"),
    ("desktop.menu.toggleFullScreen", "切换全屏显示"),
    ("desktop.menu.back", "后退"),
    ("desktop.menu.forward", "前进"),
    ("desktop.menu.previousSession", "上一个会话"),
    ("desktop.menu.nextSession", "下一个会话"),
    ("desktop.menu.previousProject", "上一个项目"),
    ("desktop.menu.nextProject", "下一个项目"),
    ("desktop.menu.minimize", "最小化"),
    ("desktop.menu.maximize", "最大化"),
    ("desktop.menu.documentation", "Vulkara 文档"),
    ("desktop.menu.supportForum", "支持论坛"),
    ("desktop.menu.shareFeedback", "提供反馈"),
    ("desktop.menu.reportBug", "报告错误"),
    ("desktop.menu.ariaLabel", "Vulkara 菜单"),
    ("desktop.recovery.action.relaunch", "重新启动"),
    ("desktop.recovery.action.exportLogs", "导出日志"),
    ("desktop.recovery.action.keepWaiting", "继续等待"),
    ("desktop.recovery.action.quit", "退出"),
    ("desktop.recovery.loadFailed", "Vulkara 加载失败"),
    ("desktop.recovery.terminated", "Vulkara 窗口意外终止"),
    ("desktop.recovery.unresponsive", "Vulkara 未响应"),
    (
        "desktop.recovery.unresponsive.detail",
        "你可以重新启动应用、打开日志或继续等待。",
    ),
    (
        "desktop.recovery.loadFailed.detail",
        "窗口：{{window}}\nURL：{{url}}\n错误：{{code}} {{description}}",
    ),
    (
        "desktop.recovery.terminated.detail",
        "窗口：{{window}}\n原因：{{reason}}\n代码：{{code}}",
    ),
    ("desktop.recovery.unknown", "<未知>"),
    ("desktop.dialog.chooseFolder", "选择文件夹"),
    ("desktop.dialog.chooseFile", "选择文件"),
    ("desktop.dialog.chooseSources", "选择文件夹或文件"),
    ("desktop.dialog.saveFile", "保存文件"),
    ("desktop.dialog.files", "文件"),
    ("desktop.onboarding.defaultProject", "默认项目"),
    ("desktop.picker.error.notSelected", "文件选择器未选择文件"),
    (
        "desktop.picker.error.sizeLimit",
        "所选附件超过 {{limit}} MB 的限制",
    ),
    ("desktop.contextMenu.spellcheck", "拼写检查"),
    ("desktop.contextMenu.spellcheckLanguages", "拼写检查语言"),
    ("desktop.tray.tooltip", "Vulkara"),
    ("desktop.tray.show", "显示主窗口"),
    ("desktop.tray.quit", "退出"),
];
