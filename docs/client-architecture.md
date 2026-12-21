# Vulkara 客户端架构与前端迁移方案

本文整理 Electron 桌面客户端（`packages/desktop`、`packages/app`、`packages/ui`、`packages/client`）
的架构与模块，并给出迁移到 `vulkars` Rust + GPUI 工作区后的落位、接口契约、配置和接线方式。
后端（`kernel`、`server`、`protocol`）的迁移见 [backend-architecture.md](./backend-architecture.md)。

## 1. 分层与依赖方向

Electron 侧是「主进程（Node） + preload IPC 桥 + 渲染进程（SolidJS）」三层；Rust 侧收敛为
单进程 GPUI 桌面应用（`app`）+ 本地后台服务（`server`/`service`），IPC 边界消失，改为进程内
直接调用。

```text
kernel ──▶ protocol
  ▲
  │
server ──▶ protocol
  ▲
  │ (HTTP/SSE，仅经由 client)
  │
client ──▶ protocol

app ──▶ ui ──▶ gpui
 │
 ├────▶ protocol
 ├────▶ client
 ├────▶ platform      （原生窗口/菜单/文件/深链/诊断/更新/单实例）
 ├────▶ store         （本地持久化：设置/窗口/草稿/路径）
 └────▶ service       （后台 CLI 服务定位、启动、探活、凭据）

ui、platform、store、service、client 互不依赖 app；任何下层都不依赖 `app`。
```

模块化硬约束（评审时逐条检查）：

1. **单一职责**：每个 crate / `app` 子模块只有一个变化原因。UI 控件只在 `ui`；
   平台能力只在 `platform`；持久化只在 `store`；服务生命周期只在 `service`；
   远端契约只在 `client`/`protocol`；业务屏幕只在 `app::<domain>`。
2. **低耦合**：
   - `app` 的功能域之间**不互相引用**；跨屏幕跳转只通过 `navigation::{Route, Navigation}`；
   - 跨域共享的运行时能力（平台、服务器连接、持久化、文案）统一经 `app::runtime`；
   - 屏幕模块不直接读写文件、不直接发 HTTP、不直接调用 `kernel`/`server`，
     全部经 `runtime`/`client`/`store`/`platform` 的公开接口；
   - `ui` 不包含任何业务状态，也不依赖 `app`/`protocol`/`client`。
3. **可扩展**：新增一个屏幕 = 新增 `crates/app/src/<domain>/` 实现统一的 `Screen` 契约，
   在 `navigation::Route` 加一个变体，在 `root` 的路由分发里挂一项；不改其它域。
4. **主题与文案**：颜色/圆角/阴影/尺寸只取自 `crates/ui/src/theme.rs`，其值来自
   `packages/ui/src/styles/tokens/theme.css`；界面文案直接写中文（与现有 Rust 界面一致），
   菜单文案取自 `packages/app/src/runtime/i18n/zh.ts` 并落在 `crates/platform/src/menu.rs`。

## 2. Electron 客户端 → Rust 映射

### 2.1 进程与基础设施

| Electron 位置 | 职责 | Rust 落位 |
| --- | --- | --- |
| `packages/desktop/src/main/windows`、`native` | 窗口、标题栏、外观、原生菜单、缩放、全屏 | `platform::window`、`platform::menu`；UI 侧组装在 `app::shell`、`app::root`、`app::menu` |
| `packages/desktop/src/main/files`、`lifecycle`、`deep-links` | 文件选择、外链、生命周期、深链 | `platform::files`、`platform::lifecycle`、`platform::deep_link` |
| `packages/desktop/src/main/diagnostics`、`update` | 日志与诊断、更新 | `platform::diagnostics`、`platform::update` |
| `packages/desktop/src/main/service` | 后台 CLI 服务定位、启动、探活、凭据 | `service::{background, cli_stage, credentials, probe, shell_env}` |
| `packages/desktop/src/main/storage` | 设置、窗口快照、草稿、安装状态 | `store::{paths, settings, window, draft, state}` |
| `packages/desktop/src/main/plugin`、`knowledge` | 插件宿主、知识库导入/转换/监听 | 原生能力后续落 `platform`/`kernel`/`service`，前端经 `app::runtime::platform` 调 |
| `packages/desktop/src/preload`、`shared/ipc-rpc` | IPC 桥与契约 | **消失**；渲染进程直接调 `app::runtime::platform` → `platform`/`store`/`service`，HTTP 走 `client` |
| `packages/desktop/src/renderer` | 桌面启动、缩放、路由存储、通知 | `app::runtime`（平台适配）、`app::shell`（路由/布局）、`app::root`（启动） |
| `packages/client`（~19k LOC） | HTTP/SSE 生成式客户端、探活 | `crates/client`（已有 `Client`/`EventStream`/`transport`） |
| `packages/ui/src/styles/tokens/theme.css` | 唯一设计 token 来源 | `crates/ui/src/theme.rs` |

### 2.2 前端功能域（`packages/app/src` → `crates/app/src`）

| Electron 域 | 体量（文件 / LOC） | Rust 模块 | 主入口 / 路由 | 说明 |
| --- | --- | --- | --- | --- |
| `shell/` | 129 / 23.4k | `app::shell` | 窗口壳层 | 标题栏、菜单栏、侧栏、侧面板、布局状态、标签页、命令面板、通知、错误 |
| `runtime/` | 148 / 25.3k | `app::runtime` | 运行时适配 | 平台能力、多服务器连接与健康状态、持久化命名空间/草稿、i18n、插件宿主桥 |
| `session/` | 158 / 24.2k | `app::session` | `/server/:server/session/:id` | 会话头、时间线/步骤、请求/权限停靠、命令与导出 |
| `composer/` | 60 / 14.6k | `app::composer` | 会话输入区 | 编辑器、附件、草稿历史、建议补全 |
| `settings/` | 91 / 18.1k | `app::settings` | `/settings` | 设置模型/持久化 schema 与各分页 |
| `home/` | 33 / 4.1k | `app::home` | `/` | 首页项目/会话列表、草稿入口 |
| `new-session/` | 18 / 3.1k | `app::new_session` | `/new-session` | 位置/项目/工作区选择与启动流程 |
| `workspaces/` | 32 / 4.6k | `app::workspaces` | 侧面板文件树 | 文件树、内容缓存、选择对话框、路径键 |
| `explore/` | 9 / 3.5k | `app::explore` | `/explore/:section?/:id?` | 插件与技能市场/已安装 |
| `knowledge/` | 26 / 5.7k | `app::knowledge` | `/knowledge` | 知识库书架、导入、同步、检索 |
| `inbox/` | 7 / 1.2k | `app::inbox` | `/inbox` | 收件箱列表、筛选、详情 |
| `scheduled/` | 9 / 2.0k | `app::scheduled` | `/scheduled` | 定时任务、周期描述与编辑 |
| `providers/` | 51 / 7.5k | `app::providers` | 设置/连接对话框 | 提供商目录、模型管理、登录/连接流程 |
| `servers/` | 26 / 2.1k | `app::servers` | `/connect` | 服务器连接、配对/兑换、注册表管理 |
| `voice/` | 26 / 3.6k | `app::voice` | 语音浮层 | 通话状态机、回复、工具、传输 |
| `plugin`（`runtime/plugin`） | 100+ | `app::plugin` + `app::runtime` | `/plugins/:plugin/:surface` | GUI 插件插槽/面板/命令/对话框/通知契约 |
| `startup/` | 1 / 36 | `app::root` + `app::runtime` | 启动 | 首屏就绪信号与初始化流程 |

### 2.3 `app` crate 目录结构

```text
crates/app/src/
  main.rs            进程入口：安装菜单、打开窗口（应用级）
  lib.rs             模块声明
  root.rs            根视图：窗口配置、Navigation、壳层与路由屏幕组装
  menu.rs            菜单动作 MenuAction 与 GPUI/macOS/Windows 分发
  navigation.rs      共享路由契约：Route、SettingsPage、Navigation 实体
  stream.rs          演示打字流（保留，待真实会话数据替代）
  shell/             标题栏、菜单栏、侧栏、侧面板；新增 layout/tabs/commands/notifications
  runtime/           平台适配、服务器连接、持久化、i18n
  session/           会话屏幕（timeline/requests/header/model）
  composer/          输入区（editor/attachments/history/suggestions）
  settings/          设置模型与分页
  home/ explore/ inbox/ knowledge/ new_session/ providers/ scheduled/ servers/ voice/ workspaces/ plugin/
```

## 3. 接口契约

### 3.1 路由与导航（`crates/app/src/navigation.rs`，主 agent 维护）

- `Route`：`Home`、`NewSession { draft_id }`、`Session { server, session_id }`、
  `Settings { page: Option<SettingsPage> }`、`Explore { section, id }`、`Knowledge`、
  `Scheduled`、`Inbox`、`Connect { url }`、`Components`、`Plugin { plugin, surface }`。
- `SettingsPage`：`General`、`Appearance`、`Keybinds`、`Permissions`、`Workspaces`、
  `Experimental`、`Notifications`、`Memory`、`Models`、`Providers`、`Servers`、`Trash`、`About`。
- `Navigation`（GPUI 实体）：`route()`、`navigate(route, cx)`、`back/forward`、`can_go_back/forward`。
  以 `cx.new(|_| Navigation::new())` 挂在 `VulkarsApp` 上，`cx.observe(...)` 驱动刷新。

### 3.2 屏幕模块契约（所有功能域统一）

每个域在 `crates/app/src/<domain>/mod.rs` 对外只暴露一个屏幕入口（以及必要的私有模型）：

```rust
pub struct Screen {
    navigation: Entity<crate::navigation::Navigation>,
    // 域内私有模型/状态
}

impl Screen {
    pub fn new(
        cx: &mut gpui::Context<Self>,
        navigation: Entity<crate::navigation::Navigation>,
    ) -> Self { /* ... */ }
}

impl gpui::Render for Screen {
    fn render(&mut self, window: &mut gpui::Window, cx: &mut gpui::Context<Self>) -> impl gpui::IntoElement {
        /* ... */
    }
}
```

约定：

- **无参外部依赖**：屏幕通过 `runtime` / `client` / `store` 的公开接口取数据；暂未就绪的
  下游（如服务器数据）用域内模型占位，并在交付说明里标出待接线点。
- **屏幕不互相引用**：需要跳转时调用 `navigation.update(cx, |nav, cx| nav.navigate(..., cx))`。
- **异步**：用 `cx.spawn(async move |this, cx| { ... }).detach()`；等待期间置 `loading`，
  不得阻塞 UI 线程；跨线程数据用 `cx.background_executor()`。
- **文案**：中文硬编码；快捷键展示用 `platform::menu::accelerator_label`。
- **样式**：只用 `ui::theme::Theme` 的 token 与 `ui::widgets`/`ui::components` 的公开控件，
  不在域内写死十六进制颜色；确需新 token 提给 `ui` 模块并补进 `theme.rs` 与来源注释。
- 当前 `session::answer::render(theme, &stream)` 是迁移前遗留的演示接口，整合阶段由 `root`
  改为渲染 `session::Screen` + `composer::Screen`；`session` 模块在迁移期间保留它以保证可编译。

路由到屏幕的装配（`root.rs`，整合阶段由主 agent 完成）：

| `Route` | 屏幕 |
| --- | --- |
| `Home` | `home::Screen` |
| `NewSession { .. }` | `new_session::Screen` |
| `Session { .. }` | `session::Screen` + `composer::Screen` |
| `Settings { page }` | `settings::Screen` |
| `Explore { .. }` | `explore::Screen` |
| `Knowledge` | `knowledge::Screen` |
| `Scheduled` | `scheduled::Screen` |
| `Inbox` | `inbox::Screen` |
| `Connect { .. }` | `servers::ConnectScreen` |
| `Plugin { .. }` | `plugin::Screen` |
| `Components` | 开发用占位 |

### 3.3 壳层接口（`app::shell`）

- `shell::titlebar::render(theme, streaming, menu_bar, on_restart) -> AnyElement`：
  左侧段（macOS 红绿灯占位 + 侧栏开关；Windows 侧栏开关 + 扁平菜单栏 `MenuBar`）、中段、右侧段。
- `shell::menu_bar::MenuBar`：`MenuBar::new()`，实现 `Render`；数据来自
  `platform::menu::{bar_menus, Entry, Item, Role, Toggle}`；面板行点击派发
  `crate::menu::MenuAction`；点击外部关闭、悬停切换顶级菜单。
- `shell::sidebar::render(theme)`、`shell::side_panel::render(theme)`：迁移期间保持签名；
  侧栏条目、项目/会话列表、文件树后续通过新增公开接口接入 `Navigation` 与 `workspaces`。
- 新增能力建议拆子模块：`layout.rs`（侧栏/面板/宽度/持久化状态）、`tabs.rs`（标签页模型）、
  `commands.rs`（命令注册表与命令面板）、`notifications.rs`（站内通知/toast 状态机）。
- 所有左侧段/面板点击区域使用 `stop_propagation`，避免触发窗口拖拽。

### 3.4 运行时接口（`app::runtime`）

对应 `packages/app/src/runtime`，是功能域访问外部世界的唯一适配层：

- `platform`：`Platform` 能力封装（打开外链/本地路径、文件对话框、通知、剪贴板、缩放、
  全屏、字体列表、语音/权限、诊断日志、插件桥），内部委托 `crates/platform`；
  每次调用返回 `Result<_, PlatformError>`，不 panic。
- `server`：`ServerConnection`（HTTP/插件/本地服务器）、`ServerKey`、`ServerRegistry`
  （持久化服务器列表、当前选择、健康状态机、登录/未授权状态）、`ServerData` 领域数据模型；
  网络请求只走 `crates/client::Client`。
- `persistence`：`Persist` 目标键（`global`/`window`/`workspace`/`server_global`）、
  设置 schema 与草稿存储契约；实际读写委托 `crates/store`（未实现前提供内存/默认值占位）。
- `i18n`：`Locale` 检测（默认中文）、桌面原生菜单标签与 `platform::menu` 的映射；
  业务界面文案不强制走字典。
- 已知持久化键（来自 Electron 代码，迁移时保持同名以便兼容）：
  `settings.v3`、`language`、`layout`（旧键 `layout.v6`）、`model`、`server`、
  `default` 全局存储 `vulkara.global.dat`、窗口存储 `vulkara.window`、
  工作区键 `Persist.workspace(path, key)`（Windows 路径统一正斜杠）、
  `home.servers`、`home.pinned-sessions`、`inbox.resolved`、`inbox.seen`、
  `replica.sidebar.sessions`、`command.catalog.v1`、`plugin.servers` 等。

### 3.5 UI 接口（`crates/ui`）

- `theme.rs`：`Colors`（浅/深）、`Layout`、`Theme::{light, dark, from_appearance, menu_shadow}`。
  现有字段：`main_bg/titlebar_bg/sidebar_bg/raised_bg/hover_bg/active_bg/send_bg/text_base/
  text_row/text_secondary/text_muted/hairline/accent/success/avatar_bg/menu_bg/menu_border/
  menu_separator/menu_item_hover/menu_bar_text/text_weak/icon_secondary/icon_primary`。
- `widgets.rs`（迁移中可扩展为 `widgets/` 或多个文件并在 `lib.rs` 重导出）：现有
  `sidebar_toggle`、`icon_chip`、`tab_chip`、`section_label`；本轮补充通用控件：
  `button`（primary/secondary/ghost/danger）、`icon_button`、`text_input`、`search_input`、
  `checkbox`、`switch`、`segmented`、`list_row`、`badge`、`surface`/`card`、`dialog`/`popover`、
  `empty_state`、`spinner`。所有控件只接收 `&Theme` 与数据/回调，不持业务状态。

### 3.6 菜单与动作（`platform::menu` + `app::menu` + `app::shell::menu_bar`）

- 数据：`platform::menu::MENUS` 七个顶层菜单（文件/编辑/视图/窗口/帮助等），按平台过滤；
  `bar_menus(Platform::host())` 取 Windows 平铺的 file/edit/view。
- 渲染：macOS 用 GPUI 原生菜单（`menu::install` 中 `bind_keys` + `set_menus`）；
  Windows 用 `shell::menu_bar` 自绘（触发按钮 28px 高、圆角 8px；面板圆角 12px、
  最小宽 180px、最大宽 360px、行高 30px、分隔线 1px）。
- 动作：`MenuAction { id }` 由 `menu::perform` 分发；`window.*`、`app.relaunch/quit/hide`、
  `view.toggleFullscreen` 已接 GPUI API；`about`、`edit.*`、缩放、命令类暂为占位。
- 新增菜单项必须同时在 `platform::menu` 数据、`menu::perform` 分发（或显式占位）与
  `zh.ts` 文案中登记。

## 4. 配置与数据

### 4.1 设置 schema（`packages/app/src/settings/model.tsx`）

- `general`：`releaseNotes?`、`showCustomAgents`、`timelineWidth`（focused/comfortable/wide）、
  `newQuestionUI`、`mobileTitlebarPosition`、`mobileDiffWrap?`、`followUpBehavior`
  （kinbox/steer）、`transcriptView`（compact/standard/detailed/verbose）、`collapseTiming`
  （completion/next-input）。
- `appearance`：`fontSize`、`mono`/`sans`/`terminal` 字体、`sidebarOpen?`、`sidebarWidth?`、
  `reduceMotion`（system/always/never）。
- `keybinds`：`Record<string,string>`（动作到快捷键）。
- `permissions`：`autoApprove`、`autoApproveProjects`（按 server scope + project id）。
- `workspaces`：`defaultDestination`（local/new）。
- `experimental`：`crossDeviceShare`。
- `notifications`：`agent`/`permissions`/`questions`/`errors`。
- `sounds`：`agentEnabled/agent`、`permissionsEnabled/permissions`、
  `questionsEnabled/questions`、`errorsEnabled/errors`。
- 迁移规则：旧值 `reduceMotion` 的 `on/off` → `always/never`；`followUpBehavior` 的
  `queue` → `kinbox`；`appearance.sans == "Inter"` → 空串（默认字体）。
- 默认值：`timelineWidth = comfortable`、`followUpBehavior = kinbox`、
  `transcriptView = standard`、`collapseTiming = completion`、`reduceMotion = system`、
  `showCustomAgents = false`、`newQuestionUI = false`、`notifications.permissions/questions = true`、
  `sounds.*Enabled = true` 等（完整默认值以 `defaultSettings` 为准）。

### 4.2 窗口与主题

- 窗口：1280×800，最小 960×600；透明标题栏（`TitlebarOptions.appears_transparent`）、
  macOS 红绿灯位置 `(14, 15)`、`app_owns_titlebar_drag: true`。
- 布局 token：侧栏宽 280、侧面板宽 320、标题栏高 48、会话最大宽 650、输入区高 88。
- 主题：只随系统外观（`window.appearance()`）切换浅/深，订阅 `observe_window_appearance`。
- 字号设置只影响会话正文（Electron 的 `--content-font-size`），界面 chrome 固定 14px 基准。

### 4.3 平台菜单与快捷键

- 菜单数据源：`packages/app/src/shell/commands/desktop-menu.ts`；
  中文标签：`packages/app/src/runtime/i18n/zh.ts`（`desktop.menu.*`）。
- 角色项默认加速键：undo `cmd-z`、redo `shift-cmd-z`、cut `cmd-x`、copy `cmd-c`、
  paste `cmd-v`、selectAll `cmd-a`、hide `cmd-h`、hideOthers `alt-cmd-h`、quit `cmd-q`、
  reload `cmd-r`、toggleDevTools `alt-cmd-i`、toggleFullscreen `ctrl-cmd-f`。
- Windows 显式加速键：`Ctrl+Shift+N`（新窗口）、`Ctrl+Shift+W`（关闭窗口）、`Ctrl+,`（设置）、
  `Ctrl+0`（重置缩放）、`Ctrl+=`（放大）、`Ctrl+-`（缩小）。

## 5. 子 Agent 分工（Wave 1，并行）

每个子 agent **只写自己表内的路径**；共享文件（`Cargo.toml`、`lib.rs`、`root.rs`、
`navigation.rs`、`menu.rs`、`main.rs`、`docs/`、`crates/ui`（除 ui agent））只读。
需要改公共接口时在交付说明里提出，由主 agent 整合。

| 子 agent | 独占路径 | 迁移内容 | 对照 TS 源 | 对外接口 |
| --- | --- | --- | --- | --- |
| `agent-shell` | `crates/app/src/shell/**` | 标题栏/菜单栏收敛、侧栏条目与选中态、侧面板、布局状态、标签页模型、命令注册表/面板模型、通知/toast 模型 | `packages/app/src/shell/**`、`titlebar/**`、`replica/**` | 保留 `titlebar::render`、`sidebar::render`、`side_panel::render`、`MenuBar::new` 签名；新增公开模型/组件 |
| `agent-runtime` | `crates/app/src/runtime/**`、`crates/app/src/plugin/mod.rs` | 平台适配 trait 与原生委托、服务器连接/健康状态机、持久化命名空间/草稿/settings 默认与迁移、i18n/locale、插件插槽契约 | `packages/app/src/runtime/**`、`packages/desktop/src/renderer/platform/**`、`shared/ipc-rpc/**` | `runtime::{platform, server, persistence, i18n}` 公开类型；`plugin::Screen`/插槽类型 |
| `agent-ui` | `crates/ui/src/**` | 主题 token 修正（`text_main`、阴影对齐 `--v2-elevation-floating`）、`sidebar_toggle` 图标改为矢量 div、通用控件库 | `packages/ui/src/styles/tokens/theme.css`、`packages/ui/src/components/**`、`navigation/menu/menu.css` | 保留现有公开项；新增控件函数/结构体 |
| `agent-session` | `crates/app/src/session/**` | 会话屏幕：会话头、时间线/步骤、消息渲染、权限/问题/请求停靠、会话命令模型 | `packages/app/src/session/**` | `session::Screen::new(cx, navigation)` + `Render`；保留 `answer::render` 旧签名 |
| `agent-composer` | `crates/app/src/composer/**` | 输入区屏幕：编辑器模型、附件、草稿历史、建议补全、提交状态 | `packages/app/src/composer/**`、`session/composer/**` | `composer::Screen::new(cx, navigation)` + `Render` |
| `agent-settings` | `crates/app/src/settings/**` | 设置模型/schema/默认值/迁移；设置分页（通用、外观、快捷键、权限、工作区、实验、通知、记忆、模型、提供商、服务器、回收站、关于） | `packages/app/src/settings/**` | `settings::Screen::new(cx, navigation)` + `Render`；`settings::Model`/`Settings` 公开类型 |
| `agent-workspace` | `crates/app/src/home/**`、`new_session/**`、`workspaces/**` | 首页（项目/会话列表与草稿入口）、新建会话（位置/项目/工作区选择）、工作区文件树与路径键/选择模型 | `packages/app/src/home/**`、`new-session/**`、`workspaces/**` | `home::Screen`、`new_session::Screen`、`workspaces::{FileTree, 模型类型}` |
| `agent-catalog` | `crates/app/src/explore/**`、`providers/**`、`servers/**` | 探索页（插件/技能）、提供商目录/模型/登录连接模型、服务器连接与注册表 | `packages/app/src/explore/**`、`providers/**`、`servers/**` | `explore::Screen`、`servers::ConnectScreen`、`providers` 模型与对话框接口 |
| `agent-library` | `crates/app/src/knowledge/**`、`inbox/**`、`scheduled/**`、`voice/**` | 知识库书架/导入/检索、收件箱、定时任务、语音通话状态机与浮层模型 | `packages/app/src/knowledge/**`、`inbox/**`、`scheduled/**`、`voice/**` | `knowledge::Screen`、`inbox::Screen`、`scheduled::Screen`、`voice` 模型/浮层 |

并发约定：

- 每个子 agent 只改独占路径；不得修改其它 agent 的目录或共享文件。
- 含中文的 `.rs` 用 `write`/`edit` 修改，不用 PowerShell 重定向/`Set-Content`。
- 验证：在 `vulkars` 下运行 `$env:RC='C:\Program Files (x86)\Windows Kits\10\bin\10.0.26100.0\x64\rc.exe'; cargo check -p app`；
  只修复自己目录内的错误，其它目录的报错可能是其他 agent 正在编辑，不要改；交付说明里列出
  自己文件的错误状态（应为零）、公开 API、需要的接线、未完成项。
- 纯逻辑模型应有 `#[cfg(test)]` 单测（至少覆盖状态机/默认值/迁移/布局算法）。
- 不要启动或操作 Dev 客户端；不要提交 git。

## 6. 后续阶段

- **Wave 2（整合）**：`root.rs` 路由分发接线 `shell` 与各 `Screen`；`runtime` 接入 `client` 与
  `platform`/`store` 真实实现；`menu.rs` 补命令类动作与设置页跳转；Windows 菜单栏点击外部关闭、
  Esc 关闭、勾选项同步；真实会话数据流（SSE `Event` → `session` 模型）。
- **Wave 3（深化）**：`plugin` 宿主与 GUI 插件插槽、`voice` 实际传输、`knowledge` 本地扫描/转换、
  工作区文件树与内容缓存、命令面板与快捷键下发、窗口状态持久化、诊断与更新、性能验证。
