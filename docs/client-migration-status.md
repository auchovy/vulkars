# 客户端迁移进度交接记录

- 日期：2026-12-21
- 工作区：`D:\dev\projects\vulkars`（Rust + GPUI，正从 `packages/desktop` + `packages/app` + `packages/ui` 迁移）
- 架构与分工方案见：[client-architecture.md](./client-architecture.md)（已完成）
- 后端迁移参考：[backend-architecture.md](./backend-architecture.md)

## 1. 当前状态一览

| 项 | 状态 |
| --- | --- |
| `cargo check -p app --tests` | ✅ 通过（仅根 `Cargo.toml` 的 `server`/`vfs` unused workspace dependency 警告） |
| `cargo test -p ui` | ✅ 7 passed |
| `cargo test -p app --lib` | ⚠️ 364 passed / **25 failed**（清单见第 4 节） |
| 9 个前端模块子 agent 并行迁移 | ✅ 代码已全部落盘，`app` + `ui` 均可编译 |
| `root.rs` 路由/屏幕接线 | ❌ 尚未做，仍是旧的演示流接线 |
| 菜单动作、持久化、真实后端数据流 | ❌ 尚未接入（详见第 5 节） |
| git | 48 项改动全部未提交，未创建 commit |

## 2. 已完成工作

### 2.1 基础设施与共享契约

- 工作区 crate 去前缀重命名；`client` 已加入根 `Cargo.toml` 的 `[workspace.dependencies]`。
- `crates/app/Cargo.toml` 已补依赖：`protocol`、`client`、`serde`、`serde_json`、`gpui`、`gpui_platform`、`platform`、`ui`。
- 新增 `crates/app/src/navigation.rs`（主 agent 维护）：`Route`、`SettingsPage`、`Navigation` 实体（`route/navigate/back/forward/can_go_back/can_go_forward`）及测试。
- 新增 `crates/app/src/runtime/` 模块目录，`lib.rs` 已注册 `navigation` 与 `runtime`。
- 原占位单文件已拆成目录模块（`<domain>/mod.rs`）：`composer/explore/home/inbox/knowledge/new_session/plugin/providers/scheduled/servers/settings/voice/workspaces`。
- 菜单数据与动作模型：
  - `crates/platform/src/menu.rs`：7 个顶层菜单、快捷键/标签辅助函数、Windows 触发扁平菜单 `bar_menus`。
  - `crates/app/src/menu.rs`：`MenuAction` 分发（`window.*`、`view.toggleFullscreen`、`app.relaunch/quit/hide/hideOthers/unhide`、href 外链已接 GPUI API）。
  - `crates/app/src/shell/menu_bar.rs`：Windows 自绘菜单栏（触发按钮、面板、悬停切换、点击外部关闭）。
  - `crates/app/src/root.rs`：1280×800 窗口、最小 960×600、透明标题栏、`traffic_light_position (14,15)`、`app_owns_titlebar_drag`。
- `crates/ui` 主题：
  - 新增 `Colors::text_main`（浅 `#242424` / 深 `#fafafa`），修正深色 `text_row` 为 `#fafafa`。
  - 补齐按钮/边框/表单/分段控件语义 token，全部注明 `theme.css` 来源。
  - `Theme::menu_shadow()` 对齐 `--v2-elevation-floating` 四层阴影（浅/深），已有单测覆盖。
  - `sidebar_toggle` 改为矢量 div 绘制 `layout-left` 图标。

### 2.2 各模块产出（子 agent 并行迁移）

> 所有目录均只含该域代码；域间不互相引用，跳转走 `crate::navigation`，外部能力经 `crate::runtime`。

| 模块 | 文件 | 对外接口（摘要） | 单测 |
| --- | --- | --- | --- |
| `shell` | `shell/{mod,titlebar,menu_bar,sidebar,side_panel,layout,tabs,commands,notifications,errors}.rs` | 保留 `titlebar::render`、`sidebar::render`、`side_panel::render`、`MenuBar::new`；新增 `titlebar::render_with_sidebar`、`layout`、`tabs`、`commands`、`notifications`、`errors` 模型 | 有失败（tabs/commands） |
| `runtime` | `runtime/{mod,platform,server,persistence,i18n}.rs` | `PlatformApi`/`Platform`/`WebPlatform`/`DesktopPlatform`；`ServerKey`/`ServerConnection`/`ServerRegistry`/健康状态机；`Persist` 命名空间与键规范化、草稿抽象；`Locale` 与菜单取词 | 有失败（server 1 项） |
| `plugin` | `plugin/mod.rs` | GUI 插件插槽/面板/命令/对话框/通知/设置页契约与 `plugin::Screen` | — |
| `ui` | `ui/src/{lib,theme,widgets}.rs` | 现有主题 token + 新增控件：`button`、`icon_button`、`text_input`、`search_input`、`checkbox`、`switch`、`segmented`、`list_row`、`badge`、`surface`/`card`、`dialog`/`popover`、`empty_state`、`spinner` 等 | ✅ 7 passed |
| `session` | `session/{mod,model,timeline,header,requests,commands,answer}.rs` | `session::Screen`（统一契约：`new(cx, navigation)` + `Render`；`push_event`/`load_snapshot`/`drain_outgoing`/`set_auto_approve`/`set_pinned`）；保留 `answer::render` 旧签名 | 28 项，待复跑确认 |
| `composer` | `composer/{mod,model,editor,attachments,suggestions}.rs` | `composer::Screen`（`new(cx, navigation)` + `Render`；`focus`/`accept_submission`/`finish_stream`/`stop`）；`Draft`/`History`/`Attachments`/`SubmissionState`/`Controls`/`SuggestionList` | 通过（含于 364） |
| `settings` | `settings/{mod,model,search,screen}.rs` + `settings/pages/*.rs`（13 个分页） | `settings::Screen`（`new`/`page`/`settings`/`memory`/`set_settings`/`navigate`）；`settings::model::{Settings, MemorySettings, SETTINGS_KEY="settings.v3"}` 默认值与迁移 | 通过 |
| `home` | `home/{mod,model,projects,sessions,screen}.rs` | `home::Screen`；项目/会话/草稿模型与路径辅助 | 有失败（model 2、sessions 1） |
| `new_session` | `new_session/{mod,machine,model,screen,selectors}.rs` | `new_session::Screen`；新建会话状态机与选择器 | 有失败（3 项） |
| `workspaces` | `workspaces/{mod,files,paths,selection}.rs` | `workspaces::{FileTree, ...}` 模型、路径键规范化、选择策略 | 有失败（5 项） |
| `explore` | `explore/{mod,catalog,screen}.rs` | `explore::Screen`（支持 `Route::Explore { section, id }`） | 通过（含于 364） |
| `providers` | `providers/{mod,catalog,connect,models}.rs` | 提供商目录/模型管理/连接对话框模型与可复用渲染组件 | 通过（含于 364） |
| `servers` | `servers/{mod,connect,registry,screen}.rs` | `servers::ConnectScreen`（统一契约）；服务器注册表与连接状态机 | 通过（含于 364） |
| `knowledge` | `knowledge/{mod,model,workspace,screen}.rs` | `knowledge::Screen`；导入/同步/检索/文件模型 | 有失败（3 项） |
| `inbox` | `inbox/{mod,model,screen}.rs` | `inbox::Screen`；收件箱筛选/已读/已解决模型 | 通过 |
| `scheduled` | `scheduled/{mod,model,machine,cron,describe,recurrence,screen}.rs` | `scheduled::Screen`；cron 解析/中文描述/周期读写与任务表单模型 | 有失败（4 项） |
| `voice` | `voice/{mod,machine,model,overlay}.rs` | 通话状态机、消息/回复/工具/交接模型与 `overlay` 渲染 | 有失败（1 项） |

> 备注：`explore/providers/servers`（catalog）与 `knowledge/inbox/scheduled/voice`（library）两个子 agent 的最终报告只到“正在后台跑 check/test”，但其文件已全部落盘，且主 agent 已用 `cargo check -p app --tests` 与 `cargo test -p app --lib` 全量覆盖。

## 3. 当前根视图接线（未变）

`crates/app/src/root.rs` 的 `VulkarsApp` 仍是旧演示结构：

```text
titlebar::render(&theme, streaming, menu_bar, on_restart)
├─ sidebar::render(&theme)
├─ session::answer::render(&theme, &stream)   // 演示打字流
└─ side_panel::render(&theme)
```

- 尚未创建 `Navigation` 实体，未按 `Route` 分发 `home::Screen`、`session::Screen`、`composer::Screen`、`settings::Screen` 等。
- `MenuAction` 的命令类动作（如“设置”跳转、编辑动作、缩放、关于）仍是占位。
- 侧栏条目尚未接入 `Navigation`，`SidebarToggle` 尚无折叠行为。

## 4. 失败单测清单（25 项）

修复时以 Electron 源为准逐项核对，**先确认是测试写错还是实现偏离 TS**，不要盲目改断言。

### 4.1 路径/键规范化类（跨模块 Shared 逻辑，最优先）

- `home::model::tests::path_helpers_normalize_separators_and_trailing_slashes`（`home/model.rs:257`，`""` vs `"/"`）
- `home::model::tests::selection_toggles_and_matches_sandboxes`（`home/model.rs:308`，`/REPO/sandbox` 大小写匹配）
- `home::sessions::tests::remove_session_records_drops_removed_ids`（`home/sessions.rs:1044`，`session_matches_directory("/REPO/")`）
- `new_session::model::tests::filename_and_matching_helpers_follow_ts`（`new_session/model.rs:785`，`""` vs `"/"`）
- `new_session::model::tests::workspace_selection_directories_deduplicates_and_skips_root`（`new_session/model.rs:824`，大小写不同的同一路径未去重）
- `workspaces::paths::tests::filename_and_directory_helpers_match_ts`（`workspaces/paths.rs:633`，截断字符 `…` vs `_`）
- `workspaces::paths::tests::workspace_selection_directories_deduplicates_by_key`（`workspaces/paths.rs:650`，`c:/other/ws/` 规范化）
- `workspaces::selection::tests::absolute_tree_path_and_selection`（`workspaces/selection.rs:852`，选中的是 `/src` 期望 `/src/`）
- `workspaces::selection::tests::picker_roots_parents_and_display`（`workspaces/selection.rs:831`，`C:/repo` vs `C:\repo`）
- `workspaces::selection::tests::picker_policy_filters_and_maps_selection`（`workspaces/selection.rs:755`，`repo/repo/src` vs `repo/src` 根路径重复）

对照源：`packages/util/src/path.ts`、`packages/app/src/workspaces/{path-key,paths}.ts`、`workspaces/files/path.ts`。

### 4.2 knowledge（3 项）

- `knowledge::model::tests::display_formatting_matches_ts_rules`（`knowledge/model.rs:858`，`format_when` 时间单位/相对时间返回值不符，`"从未"` vs `"2 分钟前"`）
- `knowledge::model::tests::file_metadata_and_processing_follow_store_rules`（`knowledge/model.rs:877`，`file_type` 返回 `Markdown` 期望 `Other`）
- `knowledge::workspace::tests::filters_by_status_folder_and_name`（`knowledge/workspace.rs:385`，筛选数量 4 vs 3）

对照源：`packages/app/src/knowledge/workspace/format.ts`、`store.ts` 及相关 model。

### 4.3 scheduled（4 项）

- `scheduled::cron::tests::rejects_invalid_cron_and_shapes`（`scheduled/cron.rs:214`，带尾随字符的 JSON 被当作合法接收，测试期望拒绝或拒绝逻辑有误）
- `scheduled::model::tests::new_task_form_tracks_name_until_edited_and_validates`（`scheduled/model.rs:523`，校验长度 53 vs 60）
- `scheduled::recurrence::tests::cron_validation_follows_field_ranges_and_steps`（`scheduled/recurrence.rs:601`，`"5 9 ? * L"` Quartz 语法判定）
- `scheduled::recurrence::tests::recurrence_reads_back_daily_weekly_monthly_and_cron`（`scheduled/recurrence.rs:543`，`0 9 * * 1-5` 被读成 Weekly 期望 Daily）

### 4.4 shell（5 项）

- `shell::commands::tests::matches_entries_by_text_and_skips_session_category`（`shell/commands.rs:712`，`matches_command_palette_entry(&entry, "session.new")` 应命中）
- `shell::tabs::tests::closed_tab_stack_dedupes_limits_and_filters_open_tabs`（`shell/tabs.rs:2012`，0 vs 1）
- `shell::tabs::tests::open_tab_first_and_preview_semantics`（`shell/tabs.rs:1758`，`["b"]` vs `["a","b"]`）
- `shell::tabs::tests::place_tabs_falls_back_to_nearest_neighbour_for_remaining_pane`（`shell/tabs.rs:1662`）
- `shell::tabs::tests::place_tabs_keeps_existing_panes_and_routes_new_tabs`（`shell/tabs.rs:1618`）

对照源：`packages/app/src/shell/tabs/*`、`shell/commands/*`。

### 4.5 其余（3 项）

- `new_session::machine::tests::failures_roll_back_and_keep_created_worktree_for_draft`（`new_session/machine.rs:745`，WorktreeCreate 失败时多了一个 `WorktreeCreate` effect，事件顺序与预期不符）
- `runtime::server::tests::sidecar_key_is_stable_and_sole_server_cannot_hide`（`runtime/server.rs:2216`，仅有一个 server 时不可隐藏/侧车合并语义不符）
- `voice::machine::tests::call_level_respects_mute_and_toggles_only_when_connected`（`voice/machine.rs:2337`，`ignored.effects.is_empty()` 失败）

## 5. 待办（按优先级）

1. **修完 25 个失败单测**：逐项对照 TS 源，确认实现还是测试的问题，修复后跑 `cargo test -p app --lib`。
2. **Wave 2 整合接线（主 agent）**：
   - `root.rs`：创建 `Navigation` 实体，按 `Route` 切换屏幕；会话路由组合 `session::Screen` + `composer::Screen`，替换 `answer::render` 演示流；`Stream`/`answer.rs` 可在接入真实 SSE 后清理。
   - `menu.rs`：补设置/快捷键/缩放/关于等命令动作，跳转走 `Navigation`。
   - `shell`：`sidebar`/`side_panel`/`SidebarToggle` 接入 `Navigation` 与 `shell::layout` 的折叠状态；`titlebar::render_with_sidebar` 用上。
   - `runtime`：把 `PlatformApi` 的占位实现接到 `platform` crate 已有能力；服务器注册表接 `client::Client`；持久化接 `store`（当前 `store`/`service` 仍是占位注释，只通过公开接口调用，不引用不存在的 API）。
   - `settings`：`settings::model::Settings` 与 `runtime::persistence` 对接，启动时加载、变更时写回。
   - `plugin`：路由 `Route::Plugin { plugin, surface }` 接 `plugin::Screen`。
3. **运行级验证（勿碰用户运行中的 Dev 客户端）**：
   - 使用 `bun run sandbox:desktop` 隔离环境验证；或本地 `vcvars64.bat` + `cargo run -p vulkars`（需先设 `$env:RC`）。
   - 验证菜单栏遗留交互：点击菜单面板外部关闭、Esc 关闭、点击面板不穿透拖窗、`ctrl--` 键绑定可解析、`sidebar_toggle` 折叠。
4. **Wave 3 深化**：真实会话数据流（SSE `Event` → `session` 模型）、插件宿主与插槽、voice 传输、knowledge 本地扫描/转换、工作区文件内容缓存、命令面板快捷键下发、窗口状态持久化、诊断/更新。
5. **收尾**：在 `vulkars` 下运行 `cargo fmt`（仅格式化自己改动过的文件更稳妥）、`cargo check --workspace --all-targets`；确认 `root.rs`/`lib.rs` 无未用告警；按仓库规范提交（未获指示前不要 commit）。

## 6. 环境与操作约束（重要）

- Windows 上编译 GPUI 必须设置：
  `$env:RC='C:\Program Files (x86)\Windows Kits\10\bin\10.0.26100.0\x64\rc.exe'`
  链接/启动还需 `vcvars64.bat` 环境。
- 推荐命令（在 `D:\dev\projects\vulkars` 下）：
  ```powershell
  $env:RC='C:\Program Files (x86)\Windows Kits\10\bin\10.0.26100.0\x64\rc.exe'
  cargo check -p app --tests 2>&1 | Out-File "$env:TEMP\vulkara_check.log" -Encoding UTF8
  cargo test -p app --lib 2>&1 | Out-File "$env:TEMP\vulkara_test.log" -Encoding UTF8
  cargo test -p ui 2>&1 | Out-File "$env:TEMP\ui_test.log" -Encoding UTF8
  ```
  读取日志用 `Get-Content -Encoding UTF8` 或 `read` 工具，避免 GBK 乱码。
- **含中文的 `.rs` 文件只用 `write`/`edit` 工具修改**，不要用 PowerShell `Get-Content`/`Set-Content`/重定向写文件。
- 不要启动或操作用户正在运行的 Dev 客户端；不要直接跑 `tsc`（用 `bun check`）。
- 并行子 agent 曾出现 `getaddrinfo ENOTFOUND hongxincy.changhong.com` 的偶发网络失败，若再分派子 agent 失败可直接重试。
- 子 agent 目录归属与并发约定见 `client-architecture.md` 第 5 节；共享文件（`Cargo.toml`、`lib.rs`、`root.rs`、`navigation.rs`、`menu.rs`、`main.rs`）由主 agent 独占。
- 除本迁移外，Rust 侧其他 agent 也有后端改动（如根 `Cargo.toml` 的 `server`/`vfs` 依赖），不要随意删除或改动不属于本次前端迁移的内容。

## 7. 2026-12-23 补充：Question 与 Inbox 链路核对

本轮补齐了 Question 自定义答案输入框和 Inbox 搜索框的编辑能力（光标、选区、
IME、复制粘贴），并核对了从后端到前端的完整链路。结论：**Question 的后端
链路完全未接；会话输入队列（inbox）后端可用但前端未接；收件箱页没有数据源。**

### 7.1 Question：UI 已就位，后端工具与协议未接

- **agent 不知道也无法调用 `question` 工具**：
  - `crates/kernel/src/tool.rs` 的 `LocalToolExecutor::catalog()` 只有
    `read`、`write`、`edit`、`glob`、`grep`、`shell`；`runner.rs` 只把
    `tools.definitions()` 传给模型，因此模型看不到 `question` 工具定义。
  - `crates/kernel/src/runtime.rs` 的系统提示词提到了 `question` 工具，
    `agent.rs` 内置 agent 的权限规则也配置了 `question`，但工具目录没有注册；
    `LocalToolExecutor::execute` 只会返回 `unknown tool: question`。
- **表单事件与回复命令不存在**：
  - `protocol::event::Event` 没有 `form.created`、`form.replied`、
    `form.cancelled`，HTTP 也缺少 `form.reply` 命令。
  - `crates/app/src/session/requests.rs` 的 `FormInfo` 与
    `on_form_created`、`on_form_cancelled`、`on_form_replied`、`submit_question`
    在 `app` 内没有调用点；`FORM_UNAVAILABLE` 仍禁用停靠表单提交，
    `session/mod.rs` 中 `DockAction::QuestionSubmit` 为空操作。
  - `crates/app/src/root.rs` 的收件箱 Resolve 分支对 `InboxAction::Form`
    只会提示缺少 `form.reply`。
- **需要补**：
  - kernel 注册 `question` 工具（schema 对照
    `vulkara/packages/core/src/tool/plugin/question.ts`：输入
    `questions`，输出 `answers`，执行时阻塞等待表单答复），并把
    `question` 工具定义真正交给模型。
  - 协议补表单类型与 `form.*` 事件、`form.reply` 命令，经 server/client
    暴露；app 把事件接到 `RequestDock`，提交时把答复回传后端并恢复时间线推进。

### 7.2 Inbox：会话队列后端可用，前端未接；收件箱页无数据源

- **任务执行中再次输入会进入后端队列等待**：
  - `crates/kernel/src/runtime.rs` 的 `submit_prompt` 默认
    `InboxDelivery::Steer`，入队后如果 `turns.is_busy(session_id)` 就直接返回；
    回合结束时 `pump_inbox()` → `advance_inbox()` 会取出队列里下一条 steer
    用户消息启动下一回合。
  - HTTP 已有 `GET /api/session/{id}/inbox` 与
    `DELETE/PATCH /api/session/{id}/inbox/{inboxID}`，client 也实现了
    `list_inbox`、`cancel_inbox`、`update_inbox`。
- **前端没有队列逻辑**：
  - `crates/app/src/root.rs` 的 `send_prompt` 只发送
    `SubmitPrompt { session_id, text }`，`client` 的 `PromptRequest` 只有
    `text`，没有 delivery 选项；忙时排队后界面没有任何“排队中”提示，
    `PromptAccepted` 到达即清空输入区的提交状态。
  - `protocol::event::Event` 没有 `session.inbox.*` 事件；kernel 的
    `inbox::enqueue` / `cancel` / `update_delivery` 只通过 `bus.record`
    写 session log，不发布实时事件。会话页没有队列状态、队列条以及编辑/取消/
    切换 steer/kinbox 的操作（Vulkara 对应
    `session/composer/queue-machine.ts` 与 `region.tsx`）。
- **收件箱页数据源未接**：
  - `crates/app/src/inbox/model.rs` 的 `permission_item`、`question_item`、
    `session_failure_item`、`schedule_item`、`knowledge_item`、`plugin_item`
    都没有调用点；`InboxState::set_live` 只被 `BackendEvent::InboxListed`
    的空数组触发。
  - `root.rs` 的 `handle_event` 丢弃了 `InboxListed` 的 `items`（注明会话输入
    队列与收件箱待办语义不同），`PluginInbox` 等事件直接忽略。
  - 结果是收件箱页始终为空；条目 Resolve 分支和搜索逻辑虽然存在，但没有条目
    来触发。
- **需要补**：
  - 把权限请求、表单、会话失败、定时任务、知识库与插件 inbox 映射进
    `InboxState`（对照 `vulkara/packages/app/src/inbox/model.ts` 与各数据源）。
  - 会话页接入会话输入队列的同步与展示，支持队列条、投递方式切换、取消与编辑；
    如需实时到达，协议补 `session.inbox.*` 事件并打通 server/SSE 到 app。
