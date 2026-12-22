// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 设置模型与持久化迁移（对应 `packages/app/src/settings/model.tsx`）。
//!
//! 字段名与 JSON 键保持 camelCase，以兼容 Electron 客户端写入的
//! `settings.v3` 文档；旧值迁移集中在 [`migrate`]，解码时逐字段回退到
//! 默认值，保证单个非法字段或损坏分区不会拖垮整份设置。

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Map, Value};

/// 设置在持久化层使用的键名；与 Electron 侧保持一致，便于直接读取同一份数据。
pub const SETTINGS_KEY: &str = "settings.v3";

/// 字号档位，界面字号与正文字号共用；快捷键按这组档位逐级调整。
pub const FONT_SIZE_OPTIONS: &[(&str, f64)] = &[
    ("12", 12.0),
    ("13", 13.0),
    ("14", 14.0),
    ("16", 16.0),
    ("18", 18.0),
    ("20", 20.0),
    ("22", 22.0),
];

/// 默认字号档位。
pub const DEFAULT_FONT_SIZE: f64 = 14.0;

/// 快捷键对字号的调整方向：每次只走一档，`Reset` 回到默认档位。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FontSizeStep {
    Larger,
    Smaller,
    Reset,
}

impl FontSizeStep {
    /// 按档位调整当前字号；已经到极限档位时保持不变。
    pub fn apply(self, current: f64) -> f64 {
        match self {
            Self::Reset => DEFAULT_FONT_SIZE,
            Self::Larger => FONT_SIZE_OPTIONS
                .iter()
                .map(|(_, size)| *size)
                .find(|size| *size > current)
                .unwrap_or(current),
            Self::Smaller => FONT_SIZE_OPTIONS
                .iter()
                .rev()
                .map(|(_, size)| *size)
                .find(|size| *size < current)
                .unwrap_or(current),
        }
    }
}

/// ScopedKey 各段之间的分隔符，对应 `runtime/server/scope.ts`。
const SCOPED_SEPARATOR: &str = "\u{0}";

/// 设置根文档。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub general: GeneralSettings,
    pub appearance: AppearanceSettings,
    pub keybinds: BTreeMap<String, String>,
    pub permissions: PermissionsSettings,
    pub workspaces: WorkspacesSettings,
    pub experimental: ExperimentalSettings,
    pub notifications: NotificationsSettings,
    pub sounds: SoundsSettings,
}

/// 通用偏好（`generalSchema`）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GeneralSettings {
    /// 由更新插件一次性拷出；保留以免设置重写时先丢掉它。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub release_notes: Option<bool>,
    pub show_custom_agents: bool,
    pub timeline_width: TimelineWidth,
    pub new_question_ui: bool,
    pub mobile_titlebar_position: MobileTitlebarPosition,
    /// 由审阅插件一次性拷出；保留以免设置重写时先丢掉它。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mobile_diff_wrap: Option<bool>,
    pub follow_up_behavior: FollowUpBehavior,
    pub transcript_view: TranscriptView,
    pub collapse_timing: CollapseTiming,
}

/// 外观偏好（`appearanceSchema`）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppearanceSettings {
    pub ui_font_size: f64,
    pub font_size: f64,
    pub mono: String,
    pub sans: String,
    pub terminal: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sidebar_open: Option<bool>,
    /// 用户拖动导航边缘固定的宽度；缺省表示使用默认列宽。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sidebar_width: Option<f64>,
    pub reduce_motion: ReduceMotion,
    pub color_scheme: ColorScheme,
}

/// 权限偏好（`permissionsSchema`）。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PermissionsSettings {
    /// 所有项目的默认值。
    pub auto_approve: bool,
    /// 覆盖默认值的项目，键为按服务器作用域与项目 ID 组合的 ScopedKey。
    pub auto_approve_projects: BTreeMap<String, bool>,
}

/// 工作区偏好（`workspacesSchema`）。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct WorkspacesSettings {
    pub default_destination: WorkspaceDefaultDestination,
}

/// 实验性功能（`experimentalSchema`）。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ExperimentalSettings {
    /// 跨设备共享默认关闭，且不会由服务器单方面开启。
    pub cross_device_share: bool,
}

/// 系统通知偏好（`notificationsSchema`）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct NotificationsSettings {
    pub agent: bool,
    pub permissions: bool,
    pub questions: bool,
    pub errors: bool,
}

/// 提示音偏好（`soundsSchema`）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SoundsSettings {
    pub agent_enabled: bool,
    pub agent: String,
    pub permissions_enabled: bool,
    pub permissions: String,
    pub questions_enabled: bool,
    pub questions: String,
    pub errors_enabled: bool,
    pub errors: String,
}

/// 时间线列宽。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TimelineWidth {
    Focused,
    #[default]
    Comfortable,
    Wide,
}

/// 移动端标题栏位置。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MobileTitlebarPosition {
    #[default]
    Top,
    Bottom,
}

/// 追问投递方式；旧值 `queue` 已迁移为 `kinbox`。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FollowUpBehavior {
    #[default]
    Kinbox,
    Steer,
}

/// 每轮工作在展开前显示的内容量。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TranscriptView {
    Compact,
    Standard,
    #[default]
    Detailed,
    Verbose,
}

/// 已结束的一轮何时折叠其工作。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CollapseTiming {
    #[default]
    Completion,
    NextInput,
}

/// 减少动态效果；旧值 `on`/`off` 已迁移为 `always`/`never`。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReduceMotion {
    #[default]
    System,
    Always,
    Never,
}

/// 界面外观配色方案。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ColorScheme {
    Light,
    Dark,
    #[default]
    System,
}

/// 工作区默认创建位置。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WorkspaceDefaultDestination {
    #[default]
    Local,
    New,
}

/// 记忆注入模式（服务端 `memory.auto_inject`，见 `memory/controllers.ts`）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MemoryInjectionMode {
    Off,
    Trigger,
    #[default]
    Vector,
}

/// 记忆设置（服务端全局配置，不属于 `Settings` 文档）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "snake_case")]
pub struct MemorySettings {
    pub auto_inject: MemoryInjectionMode,
    pub max_injected_chars: u32,
    pub max_entries: u32,
}

impl Default for MemorySettings {
    fn default() -> Self {
        Self {
            auto_inject: MemoryInjectionMode::Vector,
            max_injected_chars: 1500,
            max_entries: 200,
        }
    }
}

/// 记忆注入字符上限的档位。
pub const MEMORY_INJECTION_BUDGET_TIERS: [u32; 5] = [600, 1200, 1500, 3000, 6000];

/// 记忆列表条数上限的档位。
pub const MEMORY_LISTING_LIMIT_TIERS: [u32; 5] = [50, 100, 200, 500, 2000];

impl Default for Settings {
    fn default() -> Self {
        Self {
            general: GeneralSettings::default(),
            appearance: AppearanceSettings::default(),
            keybinds: BTreeMap::new(),
            permissions: PermissionsSettings::default(),
            workspaces: WorkspacesSettings::default(),
            experimental: ExperimentalSettings::default(),
            notifications: NotificationsSettings::default(),
            sounds: SoundsSettings::default(),
        }
    }
}

impl Default for GeneralSettings {
    fn default() -> Self {
        Self {
            release_notes: None,
            show_custom_agents: false,
            timeline_width: TimelineWidth::Comfortable,
            new_question_ui: false,
            mobile_titlebar_position: MobileTitlebarPosition::Top,
            mobile_diff_wrap: None,
            follow_up_behavior: FollowUpBehavior::Kinbox,
            transcript_view: TranscriptView::Detailed,
            collapse_timing: CollapseTiming::Completion,
        }
    }
}

impl Default for AppearanceSettings {
    fn default() -> Self {
        Self {
            ui_font_size: DEFAULT_FONT_SIZE,
            font_size: DEFAULT_FONT_SIZE,
            mono: String::new(),
            sans: String::new(),
            terminal: String::new(),
            sidebar_open: None,
            sidebar_width: None,
            reduce_motion: ReduceMotion::System,
            color_scheme: ColorScheme::System,
        }
    }
}

impl Default for NotificationsSettings {
    fn default() -> Self {
        Self {
            agent: false,
            permissions: true,
            questions: true,
            errors: false,
        }
    }
}

impl Default for SoundsSettings {
    fn default() -> Self {
        Self {
            agent_enabled: true,
            agent: "staplebops-01".to_string(),
            permissions_enabled: true,
            permissions: "staplebops-02".to_string(),
            questions_enabled: true,
            questions: "staplebops-05".to_string(),
            errors_enabled: true,
            errors: "nope-03".to_string(),
        }
    }
}

/// 已被改名的命令 ID；迁移时把旧 ID 下的自定义快捷键搬到新 ID。
pub const KEYBIND_RENAMES: [(&str, &str); 8] = [
    ("home.sessions.search.focus", "sessions.search"),
    ("app.checkForUpdates", "updater.check"),
    ("server.pair", "pairing.open"),
    ("server.ssh.add", "ssh.add"),
    ("debugBar.toggle", "debug.toggle"),
    ("session.btw", "btw.ask"),
    ("summary.toggle", "details.toggle"),
    ("session.summary.toggle", "details.toggle"),
];

impl Settings {
    /// 容忍缺失字段、非法字段与损坏分区的解码入口：先做旧值迁移，再逐字段回退默认值。
    pub fn from_value(value: Value) -> Self {
        let value = migrate(value);
        let Some(root) = value.as_object() else {
            return Self::default();
        };
        let mut settings = Self::default();

        if let Some(general) = section(root, "general") {
            settings.general.release_notes = optional_bool(general, "releaseNotes");
            apply_field(
                &mut settings.general.show_custom_agents,
                general,
                "showCustomAgents",
            );
            apply_field(
                &mut settings.general.timeline_width,
                general,
                "timelineWidth",
            );
            apply_field(
                &mut settings.general.new_question_ui,
                general,
                "newQuestionUI",
            );
            apply_field(
                &mut settings.general.mobile_titlebar_position,
                general,
                "mobileTitlebarPosition",
            );
            settings.general.mobile_diff_wrap = optional_bool(general, "mobileDiffWrap");
            apply_field(
                &mut settings.general.follow_up_behavior,
                general,
                "followUpBehavior",
            );
            apply_field(
                &mut settings.general.transcript_view,
                general,
                "transcriptView",
            );
            apply_field(
                &mut settings.general.collapse_timing,
                general,
                "collapseTiming",
            );
        }

        if let Some(appearance) = section(root, "appearance") {
            apply_field(
                &mut settings.appearance.ui_font_size,
                appearance,
                "uiFontSize",
            );
            apply_field(&mut settings.appearance.font_size, appearance, "fontSize");
            apply_field(&mut settings.appearance.mono, appearance, "mono");
            apply_field(&mut settings.appearance.sans, appearance, "sans");
            apply_field(&mut settings.appearance.terminal, appearance, "terminal");
            settings.appearance.sidebar_open = optional_bool(appearance, "sidebarOpen");
            settings.appearance.sidebar_width = optional_number(appearance, "sidebarWidth");
            apply_field(
                &mut settings.appearance.reduce_motion,
                appearance,
                "reduceMotion",
            );
            apply_field(
                &mut settings.appearance.color_scheme,
                appearance,
                "colorScheme",
            );
        }

        settings.keybinds = string_record(root.get("keybinds"));

        if let Some(permissions) = section(root, "permissions") {
            apply_field(
                &mut settings.permissions.auto_approve,
                permissions,
                "autoApprove",
            );
            settings.permissions.auto_approve_projects =
                bool_record(permissions, "autoApproveProjects");
        }

        if let Some(workspaces) = section(root, "workspaces") {
            apply_field(
                &mut settings.workspaces.default_destination,
                workspaces,
                "defaultDestination",
            );
        }

        if let Some(experimental) = section(root, "experimental") {
            apply_field(
                &mut settings.experimental.cross_device_share,
                experimental,
                "crossDeviceShare",
            );
        }

        if let Some(notifications) = section(root, "notifications") {
            apply_field(&mut settings.notifications.agent, notifications, "agent");
            apply_field(
                &mut settings.notifications.permissions,
                notifications,
                "permissions",
            );
            apply_field(
                &mut settings.notifications.questions,
                notifications,
                "questions",
            );
            apply_field(&mut settings.notifications.errors, notifications, "errors");
        }

        if let Some(sounds) = section(root, "sounds") {
            apply_field(&mut settings.sounds.agent_enabled, sounds, "agentEnabled");
            apply_field(&mut settings.sounds.agent, sounds, "agent");
            apply_field(
                &mut settings.sounds.permissions_enabled,
                sounds,
                "permissionsEnabled",
            );
            apply_field(&mut settings.sounds.permissions, sounds, "permissions");
            apply_field(
                &mut settings.sounds.questions_enabled,
                sounds,
                "questionsEnabled",
            );
            apply_field(&mut settings.sounds.questions, sounds, "questions");
            apply_field(&mut settings.sounds.errors_enabled, sounds, "errorsEnabled");
            apply_field(&mut settings.sounds.errors, sounds, "errors");
        }

        settings
    }

    /// 从 `settings.v3` 的 JSON 文本解码；空文档或损坏文本回退到默认设置。
    pub fn from_json_str(text: &str) -> Self {
        serde_json::from_str::<Value>(text)
            .map(Self::from_value)
            .unwrap_or_default()
    }

    /// 序列化为 JSON 值；供持久化层写入 `settings.v3`。
    pub fn to_value(&self) -> Value {
        serde_json::to_value(self).unwrap_or(Value::Null)
    }

    /// 序列化为 JSON 文本；供持久化层写入 `settings.v3`。
    pub fn to_json_string(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|_| "{}".to_string())
    }
}

/// 旧值迁移，对应 `settingsPersistence` 的 legacy 解码：
/// - `general.followUpBehavior`: `queue` → `kinbox`
/// - `appearance.sans`: `"Inter"` → `""`
/// - `appearance.reduceMotion`: `on` → `always`，`off` → `never`
/// - `keybinds`: 旧命令 ID 的快捷键搬到新 ID（新 ID 已有值时保留新值）
///
/// 无法识别的值原样保留，交给后续逐字段解码回退。
pub fn migrate(value: Value) -> Value {
    let Value::Object(mut root) = value else {
        return value;
    };

    if let Some(Value::Object(general)) = root.get_mut("general") {
        rename_string_value(general, "followUpBehavior", "queue", "kinbox");
    }

    if let Some(Value::Object(appearance)) = root.get_mut("appearance") {
        if appearance.get("sans").and_then(Value::as_str) == Some("Inter") {
            appearance.insert("sans".into(), Value::String(String::new()));
        }
        if let Some(motion) = appearance.get("reduceMotion").and_then(Value::as_str) {
            let next = match motion {
                "on" => Some("always"),
                "off" => Some("never"),
                _ => None,
            };
            if let Some(next) = next {
                appearance.insert("reduceMotion".into(), Value::String(next.to_string()));
            }
        }
    }

    if let Some(Value::Object(keybinds)) = root.get_mut("keybinds") {
        for (from, to) in KEYBIND_RENAMES {
            let Some(old) = keybinds.remove(from) else {
                continue;
            };
            if !keybinds.contains_key(to) {
                keybinds.insert(to.to_string(), old);
            }
        }
    }

    Value::Object(root)
}

fn rename_string_value(object: &mut Map<String, Value>, key: &str, from: &str, to: &str) {
    if object.get(key).and_then(Value::as_str) == Some(from) {
        object.insert(key.to_string(), Value::String(to.to_string()));
    }
}

fn section<'a>(root: &'a Map<String, Value>, key: &str) -> Option<&'a Map<String, Value>> {
    root.get(key)?.as_object()
}

/// 字段存在且能解码时覆盖默认值；缺失或类型/枚举值非法时保留默认值。
fn apply_field<T: DeserializeOwned>(target: &mut T, section: &Map<String, Value>, key: &str) {
    let Some(value) = section.get(key) else {
        return;
    };
    if let Ok(decoded) = serde_json::from_value(value.clone()) {
        *target = decoded;
    }
}

fn optional_bool(section: &Map<String, Value>, key: &str) -> Option<bool> {
    section.get(key).and_then(Value::as_bool)
}

fn optional_number(section: &Map<String, Value>, key: &str) -> Option<f64> {
    section.get(key).and_then(Value::as_f64)
}

/// 只保留字符串值的记录，例如 `keybinds`。
fn string_record(value: Option<&Value>) -> BTreeMap<String, String> {
    value
        .and_then(Value::as_object)
        .map(|map| {
            map.iter()
                .filter_map(|(key, value)| {
                    value.as_str().map(|text| (key.clone(), text.to_string()))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// 只保留布尔值的记录，例如 `permissions.autoApproveProjects`。
fn bool_record(section: &Map<String, Value>, key: &str) -> BTreeMap<String, bool> {
    section
        .get(key)
        .and_then(Value::as_object)
        .map(|map| {
            map.iter()
                .filter_map(|(key, value)| value.as_bool().map(|flag| (key.clone(), flag)))
                .collect()
        })
        .unwrap_or_default()
}

/// 按服务器作用域与项目 ID 生成项目级设置的键，对应 `projectSettingsKey`。
pub fn project_settings_key(scope: &str, project_id: Option<&str>) -> Option<String> {
    let project = project_id?;
    Some(format!("{scope}{SCOPED_SEPARATOR}{project}"))
}

/// 项目是否会在不询问的情况下自动批准请求。
pub fn auto_approves(settings: &Settings, scope: &str, project_id: Option<&str>) -> bool {
    project_settings_key(scope, project_id)
        .and_then(|key| {
            settings
                .permissions
                .auto_approve_projects
                .get(&key)
                .copied()
        })
        .unwrap_or(settings.permissions.auto_approve)
}

/// 服务器上是否存在任何自动批准（默认开启，或至少一个项目覆盖为开启）。
pub fn auto_approves_on_server(settings: &Settings, scope: &str) -> bool {
    if settings.permissions.auto_approve {
        return true;
    }
    let prefix = format!("{scope}{SCOPED_SEPARATOR}");
    settings
        .permissions
        .auto_approve_projects
        .iter()
        .any(|(key, flag)| *flag && key.starts_with(&prefix))
}

/// 格式化用户输入的字体族列表：去除会破坏内联 CSS 的字符、丢弃空项，
/// 普通字体名加引号，通用族与系统关键字保持不加引号。
/// 对应 `@vulkara/ui/font` 的 `normalizeFontFamily`。
pub fn normalize_font_family(value: &str) -> String {
    value
        .split(',')
        .filter_map(|piece| {
            let cleaned: String = piece
                .chars()
                .filter(|ch| {
                    !ch.is_control()
                        && !matches!(ch, '"' | '\'' | '<' | '>' | '\\' | ';' | '{' | '}')
                })
                .collect();
            let cleaned = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
            if cleaned.is_empty() {
                return None;
            }
            let keyword = cleaned.to_ascii_lowercase();
            if is_generic_font_family(&keyword) {
                Some(cleaned)
            } else {
                Some(format!("\"{cleaned}\""))
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn is_generic_font_family(lower: &str) -> bool {
    matches!(
        lower,
        "serif"
            | "sans-serif"
            | "monospace"
            | "cursive"
            | "fantasy"
            | "system-ui"
            | "-apple-system"
            | "ui-serif"
            | "ui-sans-serif"
            | "ui-monospace"
            | "ui-rounded"
            | "emoji"
            | "math"
            | "fangsong"
    )
}
