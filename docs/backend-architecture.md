# Vulkara 后端架构与迁移清单

本文整理现有 TypeScript 后端（`packages/schema`、`packages/protocol`、
`packages/core`、`packages/ai`、`packages/server`）的模块、接口、配置和数据，
并给出迁移到 `vulkars` Rust 工作区的落位与拆分方式。

## 1. 边界与总原则

- **`protocol`**：跨模块、跨进程共享的领域类型和线协议（对应 TS 的
  `packages/schema` + `packages/protocol`），只放数据定义，不依赖存储、UI、平台层。
- **`kernel`**：原后端 core 收敛后的 AI 内核。所有 AI 活动——会话回合、
  模型推理、工具调用、权限审批、上下文组装、压缩、标题生成——只能发生在
  `kernel` 内。
- **`server`**：只做 HTTP/SSE 传输适配（axum）。把请求翻译成 `kernel` 命令或
  查询，转发 `kernel` 事件流；不得持有模型客户端、工具实现或直接发起外部调用。
- **`client`**：桌面/UI 侧调用 `server` 的客户端（对应 `packages/client`），
  只依赖 `protocol`。
- 外部调用边界：模型 provider 适配只在 `kernel::provider`，工具外部动作只在
  `kernel::tool` 的执行接口；两者对外均不可见（`pub(crate)`），由 `kernel`
  公开的 `Kernel` 句柄统一触发。
- 文件访问边界：工具层（read/write/edit/glob/grep）直接使用 `std::fs` 访问
  工作目录，路径统一经 `resolve_path` 规范化并限制在工作目录内（`..` 越界
  视为非法路径）；遍历跳过符号链接与 `.git`/`target`。工具测试使用临时目录
  隔离宿主环境。
- 依赖方向：`protocol` ← `kernel` ← `server`；`protocol` ← `client`；
  `app` 依赖 `client`、`ui`、`protocol`。

## 2. 现有 TS 后端 → Rust 工作区映射

| TS 包 | 体量 | 职责 | Rust 归属 |
| --- | --- | --- | --- |
| `packages/schema` | ~90 文件，含 41 表 schema、61 种 session 事件 | 领域模型与配置/事件 schema | `protocol` |
| `packages/protocol` | 35 个 API 分组、177 个端点 | HTTP API 契约与客户端生成源 | `protocol`（线协议）+ `server`（路由） |
| `packages/ai` | ~30 文件，约 4k LOC | 模型抽象、流式循环、生成/媒体/语音 | `kernel::provider` + `kernel::runner` |
| `packages/core` | 约 85.5k LOC | 全部业务能力（会话、工具、插件、MCP、知识库、记忆、调度等） | `kernel`（AI 能力）+ `store`（本地持久化） |
| `packages/server` | 约 6.1k LOC，35 个 handler 文件 | Effect HttpApi 路由、鉴权、SSE 事件流 | `server` |
| `packages/client` | 约 19k LOC | 生成式客户端、事件/服务探活 | `client`（核心）+ `service`（本地服务管理） |
| 桌面主进程 storage/service | — | 设置、窗口状态、草稿、服务生命周期 | 已有 `store`、`service`、`platform` |

## 3. Rust crate 职责

| crate | 状态 | 职责 |
| --- | --- | --- |
| `protocol` | 已补齐核心契约 | 共享契约：ID、消息、事件、权限、会话、模型、配置、工作区等 |
| `kernel` | 阶段 1/2 已实现 | 唯一 AI 活动与外部调用内核：命令入口、事件、回合执行、provider 目录/协议适配/模型探测、模型目录/解析/重试、配置/凭据/账号/shell、工具、权限、会话、SQLite 存储 |
| `server` | 核心 + 阶段 2 端点已实现 | axum HTTP 路由 + SSE 事件流 + `LocationResponse` 包装；鉴权/配对/CORS 待补齐；只调用 `kernel`/只读查询 |
| `client` | 核心 + 阶段 2 API 已实现 | 与本地 `server` 的 HTTP/SSE 客户端（info/session/permission/event/config/provider/model/credential），供 `app` 使用 |
| `store` | 占位 | 本地应用持久化：设置、窗口状态、草稿、路径解析 |
| `service` | 占位 | 本地后台 CLI 服务：暂存、启动、探活、子进程环境 |
| `platform` | 已有 | 桌面平台层：窗口、菜单、单实例、深链、更新 |
| `app` / `ui` | 已有 | GPUI 界面，不直接接触后端存储或模型 |

### 3.1 工具层路径约定

- 相对路径基于工作目录解析；绝对路径必须落在工作目录内。
- `resolve_path` 消解 `.`/`..` 后校验前缀，越界或含 `\0` 的参数视为非法路径。
- 文件工具直接调用 `std::fs`，`write` 自动创建缺失父目录；遍历跳过符号链接
  与 `.git`/`target` 目录，防止越界和循环。
- `shell` 以工作目录为进程 cwd；其子进程的文件操作不经过工具层。

## 4. kernel 内部模块（单一职责）

| 模块 | 文件 | 职责 | 可见性 |
| --- | --- | --- | --- |
| 门面 | `kernel.rs` | `Kernel` 句柄：克隆安全的命令发送器 + 事件订阅入口 | `pub` 类型，内部实现 |
| 命令 | `command.rs` | `Command` 枚举：外部进入内核的唯一入口（会话、配置、provider、模型、凭据） | `pub(crate)` |
| 运行时 | `runtime.rs` | 常驻 tokio 任务：持有 store、bus、permission、配置/凭据服务、provider/模型目录、进行中的回合表，分派命令 | `pub(crate)` |
| 回合执行 | `runner.rs` | 单回合执行链：模型循环、重试、工具调用、权限门禁、取消、usage 汇总、事件发布 | `pub(crate)` |
| 配置 | `config/` | `mod.rs`（`KernelConfig`、`ProviderConfig`）、`discovery.rs`（来源发现）、`variable.rs`（`{env}`/`{file}` 替换）、`jsonc.rs`（JSONC 解析与编辑）、`update.rs`（补丁写入）、`service.rs`（加载/合并/快照） | `KernelConfig`/`ProviderConfig` 为 `pub` |
| 凭据 | `credential.rs` | 凭据列表/创建/更新标签/激活/删除、当前选中推导与 `credential.*` 事件 | `pub(crate)` |
| 账号 | `account.rs` | 账号状态与选择查询（`account` 表） | `pub(crate)` |
| shell | `shell.rs` | 可用 shell 发现与选项列表 | `pub(crate)` |
| 模型 | `model/` | `mod.rs`（`ModelRequest`、`ModelStreamEvent`）、`catalog.rs`（可用/默认/小模型与类型过滤）、`resolver.rs`（变体、凭据、设置与协议族解析）、`retry.rs`（通用与 one-shot 重试策略） | `pub(crate)` |
| 模型适配 | `provider/` | `mod.rs`（协议族与 adapter 选择）、`catalog.rs`（provider 目录与模型合并）、`openai.rs`/`anthropic.rs`（HTTP 流式适配）、`http.rs`（超时与错误分类）、`models.rs`（`GET {baseURL}/models` 探测）、`overlays.rs`（覆盖合并）、`sse.rs`（SSE 解码）；**唯一模型外部出口** | `pub(crate)` |
| 工具 | `tool.rs`、`tool/` | `ToolDefinition`/`ToolCatalog`、`ToolExecutor` 执行边界、本地工具执行器 `LocalToolExecutor`（`read`/`write`/`edit`/`glob`/`grep`/`shell`，经 `resolve_path` 限制在工作目录内） | 类型 `pub` 但执行器 `pub(crate)` |
| 权限 | `permission.rs` | 挂起权限请求登记表、按会话答复/撤回、`oneshot` 等待 | `pub(crate)` |
| 会话 | `session.rs` | 会话信息 + 消息时间线，追加与快照 | `pub(crate)` |
| 存储 | `store.rs`、`store/` | `SessionStore` trait + `MemoryStore` + `SqliteStore`（rusqlite；完整 41 表 schema 迁移、旧库升级、会话/消息 part、KV、事件、inbox、turn diff；按 `database_path` 接入 runtime） | `pub(crate)` |
| 事件总线 | `bus.rs` | tokio `broadcast` 事件分发（容量 1024） | `pub(crate)` |
| 错误 | `error.rs` | `KernelError`（会话/模型/provider/存储/权限/运行时错误）与 provider 失败分类 | `pub` |
| ID/时钟 | `ids.rs`、`clock.rs` | 本地生成 `ses_`/`msg_`/`trn_`/`per_`/`cred_` 等 ID，Unix 毫秒时间戳 | `pub(crate)` |
| 测试 | `tests.rs` | 内核单元测试（假 provider、内存 store、权限审批、取消） | `cfg(test)` |

工作目录：`runtime::start` 解析 `KernelConfig::workspace_root`：配置时校验并
规范化宿主目录，未配置时退回进程当前目录；工具执行器使用
`LocalToolExecutor::catalog()` 与 `LocalToolExecutor::new(PathBuf)`，相对路径
基于该工作目录。

事件合同：`protocol::event::Event` 现有 31 个事件变体：核心 11 种
（`session.created`、`session.message.appended`、`session.turn.started`、
`session.assistant.delta`、`session.tool.started`、`session.tool.completed`、
`permission.requested`、`permission.resolved`、`session.turn.completed`、
`session.turn.failed`、`session.turn.cancelled`）加上 20 种执行链细化事件
（`session.execution.*`、`session.step.*`、`session.text.*`、
`session.reasoning.*`、`session.tool.input.*`、`session.tool.called/success/failed`、
`session.retry.scheduled`）；kernel 当前只发布 11 种核心事件，其余留给后续
runner 细化时接入。

## 5. TS core 模块清单与迁移优先级

### 5.1 核心执行链（第一批，直接决定内核可用性）

| 模块 | 体量（LOC） | 内容与职责 |
| --- | --- | --- |
| `session/` | 14.6k | 会话主体：`session.ts`、`store.ts`、`projector.ts`、`history.ts`、`message.ts`、`message-updater.ts`、`prompt.ts`、`inbox.ts`、`compaction.ts`、`context*.ts`、`diff.ts`、`revert.ts`、`transfer.ts`、`title.ts`、`stats.ts`、`usage.ts`、`move.ts`、`background.ts`、`instructions.ts` |
| `session/runner/` | ~2.2k | 回合执行：`index.ts`、`step.ts`、`llm.ts`、`model.ts`、`publish-llm-event.ts`、`to-llm-message.ts`、`retry.ts`、`max-steps.ts` |
| `session/model-request.ts` 等 | ~2.2k | 模型请求组装、transport、工具执行、权限/错误语义 |
| `tool.ts` + `tool/` | 8.2k | 工具注册、执行、权限边界、内置工具（文件、搜索、shell、MCP、todowrite 等） |
| `permission.ts` + `permission/` | 150+ | 权限规则集、已保存权限、审批流程 |
| `agent.ts`、`command.ts`、`skill.ts` | 300+ | 代理定义、斜杠命令、技能激活 |
| `provider.ts`、`model.ts`、`model-resolver.ts`、`models-dev.ts` | ~2k | provider/model 解析与注册、模型目录 |
| `packages/ai` | ~4k | `loop.ts`/`llm.ts` 模型步进循环、工具结果回填、错误重试、生成/媒体/语音 |
| `bus.ts`、`event-logger.ts` | ~880 | 进程内事件总线与持久化事件日志 |

### 5.2 基础设施与数据

| 模块 | 体量（LOC） | 职责 |
| --- | --- | --- |
| `database/` | ~6.3k | SQLite 连接、迁移（`migration.gen.ts` 183 行）、41 张表 schema、路径列规范化、慢查询日志 |
| `config.ts` + `config/` | ~4k | 配置发现/合并/监听、JSONC 解析、变量替换、插件与集成配置 |
| `kv.ts`、`state.ts`、`snapshot.ts`、`file-access.ts` 等 | ~1k | KV 存储、快照、文件写权限 |
| `project.ts`、`workspace.ts`、`worktree.ts`、`vcs.ts`、`git.ts` | ~4k | 项目/工作区/工作树、Git 状态与 diff |
| `filesystem.ts`、`filesystem/`、`ripgrep.ts`、`mcp.ts`、`wellknown.ts` | ~2.5k | 文件系统抽象、搜索、MCP 客户端池、well-known 发现 |
| `shell.ts`、`shell/`、`pty.ts`、`persistent-pty/` | ~5.5k | shell 解析/执行/扫描、PTY 与常驻 PTY 守护进程 |
| `credential.ts`、`account/`、`oauth/`、`integration.ts`、`reference.ts`、`websearch.ts` | ~3.5k | 凭据存储、账号、OAuth、集成与引用、联网搜索 |
| `instruction-discovery.ts`、`instructions/`、`skill.ts`、`reference.ts` | ~600 | 指令发现与作用域、技能发现 |
| `form.ts`、`job.ts`、`schedule.ts`、`rpc.ts` | ~1.9k | 表单、后台任务、调度、RPC |
| `knowledge.ts` + `knowledge/`、`memory/` | ~1.7k | 知识库分块与检索、跨会话记忆 |
| `plugin.ts` + `plugin/` | 13.4k | 插件宿主、工具/命令/代理/技能/提供商扩展、钩子、沙箱、更新 |
| `github-copilot/`、`codemode/`、`workerd/`、`image/`、`voice.ts` | ~5k | 特定 provider 适配、代码模式、workerd 运行时、图像、语音 |
| `instance.ts`、`location*.ts`、`app.ts`、`util/`、`v1/` | ~1.5k | 实例与位置生命周期、应用元信息、工具函数、v1 兼容层 |
| `effect/` | ~170 | Effect 运行时与 app-node 装配 |

### 5.3 模块迁移归属

- 会话/回合/provider/工具/权限/配置/事件/压缩/上下文 → `kernel`。
- 项目、工作区、工作树、VCS、文件系统、shell、PTY、MCP、知识库、记忆、
  调度、插件等能力的**实现** → 逐步落为 `kernel` 内部模块或子目录；对外只经
  `kernel` 命令与事件暴露，外部调用（进程、网络、文件修改）统一走 kernel 的
  执行边界。
- 本机路径、应用设置、窗口状态、草稿 → `store`（不放进 kernel）。

## 6. HTTP 接口

完整 177 个端点按 35 个分组列在 [api-endpoints.md](./api-endpoints.md)。

公共约定：

- 鉴权：`ServerAuth`。可选密码（Basic 用户名 `vulkara` + 密码），或配对签发的
  会话 token（HMAC-SHA256、30 天过期、随密码轮换失效）；cookie 名带端口
  `vulkara_session_<port>`。中间件 `authorization.ts` 统一校验。
- 会话定位：`sessionLocationLayer`、`formLocationLayer` 从路径/头解析 location。
- 错误：`schema-error.ts` 统一把 schema 校验错误转成响应。
- 事件流：`GET /api/event`（`event.subscribe`）走 `EventFeed`，把内核事件编码为
  `data: <JSON>\n\n` 的 SSE 帧；每个订阅者队列容量 4096，溢出断开。
- 核心会话端点：`session.create`、`session.list`、`session.get`、
  `session.prompt`、`session.interrupt`、`session.permission.reply`、
  `permission.request.list`、`session.messages`、`model.list`、`agent.list`、
  `config.get`、`server.info`、`event.subscribe`。

`server` crate 迁移顺序建议：先接上 `server.info`、`event.subscribe`、
`session.*`、`permission.*`、`model.list`、`agent.list`；其余 group 按域跟进。

### 6.1 Rust 已实现接口约定

JSON 字段以便于 `protocol` 类型的 serde 序列化为准（响应字段与 TS schema 对齐，
配置/模型相关字段使用 camelCase，如 `providerID`、`baseURL`、`integrationID`）；
请求/响应体为 UTF-8 JSON；SSE 帧格式为 `data: <Event JSON>\n\n`。

| 方法与路径 | 请求体 | 响应 |
| --- | --- | --- |
| `GET /api/info` | — | `{ "name": "vulkara", "version": "<pkg version>" }` |
| `POST /api/session` | `{ "title": string? }` | `SessionInfo` |
| `GET /api/session` | — | `SessionInfo[]` |
| `GET /api/session/:session_id` | — | `SessionSnapshot` |
| `POST /api/session/:session_id/prompt` | `{ "text": string }` | `204 No Content` |
| `POST /api/session/:session_id/interrupt` | — | `204 No Content` |
| `POST /api/session/:session_id/permission/:request_id/reply` | `{ "reply": "once" \| "always" \| "reject" }` | `204 No Content` |
| `GET /api/event` | — | `text/event-stream`，每帧一个 `Event` |
| `GET /api/config` | — | `ConfigEntry[]`（裸数组，低到高优先级） |
| `GET /api/config/shell` | — | `ShellOption[]` |
| `PATCH /api/experimental/config` | `ConfigPatch` | `204 No Content`，成功后重建 provider/模型目录并发布事件 |
| `GET /api/provider` | — | `LocationResponse<ProviderInfo[]>`（仅可用 provider） |
| `GET /api/provider/:provider_id` | — | `LocationResponse<ProviderInfo>`；不存在 404 |
| `POST /api/experimental/provider/models` | `{ "baseURL": string, "apiKey"?: string }` | `{ "data": [{ "id", "name"? }] }`；失败 400 且带 `kind` |
| `GET /api/model` | `types`（可重复，缺省 `chat`） | `LocationResponse<ModelInfo[]>` |
| `GET /api/model/default` | — | `LocationResponse<ModelInfo \| null>` |
| `GET /api/credential` | — | `{ "data": CredentialEntry[] }` |
| `POST /api/credential` | `CredentialCreateInput` | `{ "data": CredentialEntry }`；重复 id 409 |
| `PATCH /api/credential/:credential_id` | `{ "label": string }` | `204 No Content` |
| `POST /api/credential/:credential_id/activate` | — | `204 No Content` |
| `DELETE /api/credential/:credential_id` | — | `204 No Content` |

位置上下文：优先查询参数 `location[directory]`，其次请求头
`x-vulkara-directory`（URL 解码失败保留原值），否则为服务进程当前目录。响应
`location` 仅含 `directory` 与 `project`（`id`/`directory`/`canonical`），不输出
`workspaceID`。

错误响应统一为 `{ "error": string, "kind"?: string }`，状态码映射：
`SessionNotFound`/`PermissionNotFound`/`ProviderNotFound` → 404，
`TurnInProgress`/`CredentialExists` → 409，
`ModelNotConfigured`/`ProviderNotConfigured`/`ModelNotFound`/`VariantUnavailable`/
`ProviderModels`/`InvalidRequest` → 400，`Provider` → 502，其余 → 500。
`ProviderModels` 与 provider 探测失败在 `kind` 中给出稳定分类：
`provider.models.timeout`、`provider.models.auth`、`provider.models.address`、
`provider.models.connection`、`provider.models`。

## 7. 配置体系

### 7.1 配置文件来源与优先级

- 文档链（低到高）：全局配置目录 → 显式文件（预留）→ 目录树的 `vulkara.json(c)`
  （含 legacy `aicraft.json(c)`，存在当前文件名时不再读 legacy）→ 祖先目录中的
  项目配置目录 `.vulkara`/`.aicraft` → 系统托管目录（macOS
  `/Library/Application Support/vulkara`、Windows `ProgramData/vulkara`、其他
  `/etc/vulkara`，目录不存在时忽略）。
- 全局配置目录：`VULKARS_CONFIG_DIR`，否则 `$XDG_CONFIG_HOME/vulkars`，否则
  `~/.config/vulkars`。`vulkars-server` 另有独立启动配置文件（见 7.4）。
- 每个来源可含 `type: "document"`（带 `writable` 标记）或 `type: "directory"`
  条目；`PATCH /api/experimental/config` 写入全局可写文件（默认
  `vulkara.jsonc`），字段保留在声明它的文件中，其余写入默认目标。
- 读取前执行 `{env:NAME}` 与 `{file:path}` 变量替换，值按 JSON 字符串转义。
- 配置监听（文件变化自动重载与广播）尚未接入，留待后续阶段。
- 凭据（provider key 等）存凭据表，不写进配置文件。

### 7.2 `Config.Info` 字段

| 字段 | 类型 | 说明 |
| --- | --- | --- |
| `$schema` | string? | JSON Schema 引用 |
| `shell` | string? | 终端与 shell 工具的默认 shell |
| `model` | Selection? | 默认模型选择（session/agent 未指定时） |
| `default_agent` | string? | 默认主代理 |
| `update` | `disable`/`notify`/`auto` | 更新策略 |
| `share` | `manual`/`auto`/`disabled` | 会话分享策略 |
| `enterprise` | `{ url? }` | 企业分享服务 |
| `username` | string? | 显示名与遥测身份 |
| `timezone` | string? | IANA 时区（调度用） |
| `permissions` | Ruleset? | 工具权限规则（有序） |
| `policies` | Policy.Info[]? | provider/工具/集成访问策略 |
| `agents` | Record<string, Agent.Info>? | 代理覆盖与自定义代理 |
| `snapshots` | bool? | 撤销/回滚快照开关 |
| `watcher` | Watcher.Info? | 文件监听配置 |
| `formatter` | Formatter.Info? | 格式化器开关与覆盖 |
| `lsp` | LSP.Info? | 语言服务器配置 |
| `media` | Media.Info? | 媒体处理配置 |
| `tool_output` | ToolOutput.Info? | 工具输出截断阈值 |
| `mcp` | MCP.Info? | MCP 服务器配置 |
| `compaction` | Compaction.Info? | 会话压缩行为 |
| `skills` | string[]? | 额外技能路径或 URL |
| `commands` | Record<string, Command.Info>? | 斜杠命令定义 |
| `instructions` | string[]? | 额外指令路径或 URL |
| `references` | Reference.Info? | 命名引用目录/Git 仓库 |
| `websearch` | Selection? | 联网搜索提供商 |
| `plugins` | Plugins? | 插件启用指令与外部包声明 |
| `worktree` | Worktree.Info? | 本地工作树目录默认值 |
| `memory` | Memory.Info? | 跨会话记忆 |
| `warming` | Warming? | 近期活跃会话预热请求（默认 false） |
| `providers` | Record<string, Provider.Info>? | provider 配置（`canonical`/`name`/`env`/`package`/`compatibility`/`models`/`settings`/`headers`/`body` 等） |
| `experimental` | Experimental.Info? | 实验特性开关 |

配置补丁 `Config.Patch` 只允许改：`shell`、`plugins`、`providers`（浅合并，
`null` 删除；`models` 整表替换，单模型 `{}` 保留原条目）、`memory`（逐字段合并，
`null` 删除）。

### 7.3 `ServerOptions` 启动配置

`app`（name/version/channel）、`hostname`、`port`、`password`、`cors`、
`simulation`、`fleet`（enabled）、`database`、`pty`、`events`（persist）、
`models`、`fetch`（可替换 HTTP 实现）、`console`（poll）、`config`
（directory/project/claude/file/content）、`windows`（gitbash）、`fs`
（filewatcher/fff）。

Rust 侧：`kernel::KernelConfig`（`providers`、`default_model`、`system_prompt`、
`max_steps`、`workspace_root`、`database_path`、`config_directory`、
`config_global_directory`）与 `ProviderConfig`（id、base_url、api_key）承接运行
所需；`server::config::ServerConfig` 在其上补齐监听地址。启动配置的
`providers` 作为最低优先级来源参与 provider 目录合并，并保留为运行时凭据回退
（无凭据库条目时使用），避免破坏既有联调配置。

### 7.4 `vulkars-server` 启动与配置

- 可执行入口：`cargo run -p server --bin vulkars-server -- --config <path>`；
  配置读取顺序：`--config <path>` → 环境变量 `VULKARS_CONFIG` →
  `~/.config/vulkars/config.json`（不存在时视为空配置，完全由环境变量提供）。
- 配置文件字段：`host`（默认 `127.0.0.1`）、`port`（默认 `4096`）、
  `workspace_root`、`database`（SQLite 路径，缺省用内存存储）、
  `system_prompt`、`max_steps`、`default_model: { provider, model }`、
  `providers: { <id>: { base_url, api_key?, api_key_file? } }`。示例见根目录
  `config.example.json`。
- 解析前执行 `{env:VAR}` 与 `{file:path}` 替换（`file` 相对配置文件目录并支持
  `~`，替换值按 JSON 字符串转义），便于把密钥留给环境变量或独立文件。
- 环境变量覆盖：`VULKARS_HOST`、`VULKARS_PORT`、`VULKARS_WORKSPACE_ROOT`、
  `VULKARS_DATABASE`、`VULKARS_SYSTEM_PROMPT`、`VULKARS_MAX_STEPS`；
  `VULKARS_PROVIDER` 配合可选 `VULKARS_BASE_URL`/`VULKARS_API_KEY` 覆盖或新增
  provider（未设置 `VULKARS_PROVIDER` 时忽略这两个变量，避免与占位符冲突）；
  `VULKARS_MODEL` 设置默认模型名（provider 依次取 `VULKARS_PROVIDER`、
  `default_model.provider`、唯一已配置的 provider）。
- 内核配置目录：`KernelConfig.config_directory` 指定项目/配置位置（server 启动
  时取 `workspace_root`，其次配置文件所在目录，再次当前目录）；
  `config_global_directory` 缺省用平台全局配置目录。
- `app` 通过 `VULKARS_SERVER_URL`（默认 `http://127.0.0.1:4096`）连接后端；
  `runtime::backend` 在进程级 tokio 运行时里维护 HTTP/SSE 连接、重连与命令通道。

## 8. 数据后端

完整 41 张表及列见 [schema-tables.md](./schema-tables.md)。SQLite 迁移逻辑在
`packages/core/src/database/migration.ts` + `migration.gen.ts`，连接工厂有
Bun/Node/workerd 三种适配（Rust 侧用 rusqlite/SQLite 即可）。

按域归类：

- **账号与凭据**：`account`、`account_state`、`control_account`、`credential`。
- **事件日志**：`event`、`event_sequence`（按 `aggregate_id` 递增序号，durable
  事件带 `aggregateID`/`seq`/`version`）。
- **会话**：`session`、`session_message`、`session_part`、`session_inbox`、
  `session_turn_diff`。
- **上下文与指令**：`context_delivery`、`context_lineage`、`context_snapshot`、
  `instruction_blob`、`instruction_entry`、`instruction_state`、`mcp_instruction`。
- **知识库**：`knowledge_library`、`knowledge_folder`、`knowledge_source`、
  `knowledge_document`、`knowledge_document_text`、`knowledge_chunk`、
  `knowledge_discard`、`project_knowledge`。
- **记忆**：`memory`、`memory_source`、`memory_token`、`memory_trigger`、
  `memory_log`。
- **项目/工作区**：`project`、`project_directory`、`workspace`、`worktree`。
- **权限与调度**：`permission`、`schedule`、`job`。
- **其他**：`kv`、`blob`、`blob_ref`。

路径列约定（`database/path.ts`）：Windows 下绝对路径统一以正斜杠存储
（盘符 `C:/...` 或 UNC `//...` 也视为绝对路径），读出时按当前平台还原分隔符；
`directory` 列允许历史空串。

Rust 存储策略：`KernelConfig::database_path` 选择实现——配置后 `runtime::start`
使用 `SqliteStore::open`（自动创建父目录），未配置时退回 `MemoryStore`（测试与
临时运行）。`SqliteStore`（rusqlite bundled）按 `store/schema.rs` 中的 90 个
migration id 建完整 41 张表与 33 个索引，支持旧数据库升级，并已实现会话/消息
part、KV、durable 事件、inbox、turn diff、凭据与账号读写；`MemoryStore` 对等
实现 `SessionStore` trait 供测试使用。`BASELINE_PROJECT_ID = "prj_local"` 作为
本地默认项目。

## 9. 事件体系

- 信封（`packages/schema/src/event.ts`）：`id`（`evt_` 前缀）、`type`、`created`、
  `data`、可选 `location`/`metadata`；durable 事件额外携带
  `durable: { aggregateID, seq, version }`。
- 事件分为 durable（落 `event` 表、按聚合递增）与 ephemeral（只走总线）。
- 全局事件清单由 `event-manifest.ts` 汇总：location/models-dev/credential/
  integration/provider/model/agent/session/fs/reference/permission/plugin/project/
  worktree/command/config/skill/pty/persistent-pty/shell/form/websearch/mcp/
  session-status/tui/installation/vcs/workspace 等。
- Session 事件（`session-event.ts`，61 种）：`session.created`、`session.deleted`、
  `session.renamed`、`session.moved`、`session.forked`、`session.archived`、
  `session.unarchived`、`session.trashed`、`session.restored`、
  `session.pinned`、`session.unpinned`、`session.viewed`、
  `session.agent.selected`、`session.model.selected`、`session.metadata.updated`、
  `session.permissions`、`session.prompt.updated`、`session.instructions.updated`、
  `session.skill.activated`、`session.synthetic`、`session.stats.updated`、
  `session.context` 相关、`session.message.content.updated`、
  `session.execution.started/succeeded/failed/interrupted`、
  `session.step.started/streamed/ended/failed`、`session.text.started/delta/ended`、
  `session.reasoning.started/delta/ended`、`session.tool.called`、
  `session.tool.input.started/delta/ended`、`session.tool.success`、
  `session.tool.failed`、`session.tool.progress`、`session.shell.started/ended`、
  `session.inbox.enqueued/delivered/cancelled/delivery.changed`、
  `session.compaction.started/delta/ended/failed`、
  `session.revert.staged/committed/cleared`、`session.usage.recorded/updated`、
  `session.retry.scheduled`。
- SSE 公共流只转发 `isVulkaraEvent` 白名单内的事件；`frame()` 输出
  `data: <JSON>\n\n`。
- Rust 现状：`protocol::event::Event` 已定义 31 种事件（11 核心 + 20 执行链
  细化），`kernel::bus` 用 tokio broadcast 分发；阶段 2 已发布配置/provider/
  模型/凭据相关事件，durable 事件写入与其余执行链事件随后续阶段接入。

## 10. 迁移阶段与子 agent 拆分

### 阶段 0（本轮，主 agent）

架构文档、`protocol` 核心契约、`kernel` 骨架模块与接口边界。

### 阶段 1（已完成并整合）

| 子 agent | 负责目录 | 任务 | 状态 |
| --- | --- | --- | --- |
| `agent-protocol` | `crates/protocol/src/**` | 补全共享契约类型：config、agent、model/provider、权限规则、工作区/项目、设置、31 个事件、错误响应、`ServerInfo` | 完成 |
| `agent-tools` | `crates/kernel/src/tool*.rs`、`tool/` | 本地工具执行器与内置工具（read/write/edit/glob/grep/shell），直接经 `std::fs` 访问工作目录，测试用临时目录隔离 | 完成 |
| `agent-store` | `crates/kernel/src/store*.rs`、`store/` | `SqliteStore`（rusqlite）实现 `SessionStore` + 单测 | 完成（已接入 runtime） |
| `agent-server` | `crates/server/src/**` | axum 核心 8 端点与 SSE `/api/event`、统一错误映射、9 个集成测试 | 完成 |
| `agent-client` | `crates/client/src/**` | `Client` HTTP 方法、增量 SSE 解析 `EventStream`、`ClientError`、8 个单测 | 完成 |
| 主 agent | `kernel/{runtime,config,tests}.rs`、文档 | 接入 `LocalToolExecutor` 与工作目录解析、更新文档、统一验证 | 完成 |

并发约定：

- 每个子 agent 只改自己表中的文件；跨模块通过已定义的 `pub(crate)` 接口对接，
  需要改公共接口时先停下来说明。
- 所有子 agent 完成后由主 agent 统一执行 `cargo check --workspace` 与
  `cargo test -p kernel -p server -p client -p protocol` 并整合。

### 阶段 1.5（整合项）

- [x] `runtime::start` 存储按 `KernelConfig::database_path` 切换
  `SqliteStore` / `MemoryStore`；完整 41 表 schema、旧库升级、会话/消息 part、
  KV、事件、inbox、turn diff、凭据/账号存储已落地。
- [x] `server` 增加 `vulkars-server` 启动入口与配置加载（见 7.4）。
- [x] 配置文件发现/合并（`vulkara.json(c)`、legacy 文件名、项目配置目录、
  系统目录、`{env}`/`{file}` 替换）已接入 `kernel`/`server`。
- [x] `provider` 接入双协议流式适配（OpenAI Chat / Anthropic Messages）、错误
  分类与重试、usage、模型探测。
- [ ] 鉴权/密码/CORS（`ServerOptions` 语义）、配置监听自动重载、`runner`
  接入 20 种执行链细化事件。

### 阶段 2（配置、凭据与模型体系，已完成）

按 packages 模块边界拆分实现：

- [x] `protocol`：`config.rs`（完整 `Config.Info`/`Config.Patch`/`ConfigEntry`/
  `ShellOption`）、`model.rs`（`ProviderId`/`ModelSelection`/`ProviderInfo`/
  `ModelInfo` 等）、`credential.rs`、`account.rs`、`provider.rs`、
  `location.rs`、`error.rs` `kind`。
- [x] `kernel::config`：JSONC 解析编辑、发现顺序、`{env}`/`{file}` 变量替换、
  复合配置合并、配置补丁写入与 provider 归属文件、legacy `provider` 映射、
  `plugins`/`shell`/`memory` 补丁。
- [x] `kernel::credential`：凭据 CRUD/标签更新/激活/删除、当前选中推导与
  替代选择、`credential.*` 事件，SQLite/Memory 双实现。
- [x] `kernel::account`、`kernel::shell`：账号状态查询与可用 shell 发现。
- [x] `kernel::provider`：provider 目录合并（canonical/overlays）、OpenAI Chat
  与 Anthropic Messages 流式适配、SSE 解码、超时/错误分类/Retry-After、
  `GET {baseURL}/models` 探测与稳定错误 `kind`。
- [x] `kernel::model`：模型目录（类型过滤、排序、启用、成本过滤、`supportsText`/
  `default`/`small`）、解析器（变体、凭据注入、API key 包无认证处理）、通用与
  one-shot 重试策略。
- [x] `kernel` 运行时/命令接线：配置读取/更新、shell 列表、provider 列表/获取/
  探测、模型列表/默认、凭据列表/创建/更新/激活/删除；配置更新重建目录并发布
  `config.updated`/`provider.updated`/`model.updated`；回合执行接入模型解析、
  reasoning 收集与无输出前重试。
- [x] `server`：按域拆分 handlers（config/provider/model/credential/session）、
  `LocationResponse` 包装、`{data}` 响应体、错误 404/409/400/502 与 `kind`
  映射、路由与集成测试。
- [x] `client`：阶段 2 API（config/shell/provider/model/credential）、位置
  query 编码、错误 `kind` 解析、请求体契约单测。
- [x] 验证：`cargo test -p protocol -p kernel -p server -p client` 全部通过，
  `cargo check -p protocol -p kernel -p server -p client --tests` 无警告。

### 阶段 3（下一步：协议事件与内核执行链，待开始）

- [ ] 回合执行链细化事件与 durable 事件写入。
- [ ] 会话消息持久化与事件重放、待办 inbox、turn diff。
- [ ] 上下文组装、压缩与标题生成（复用 `ModelResolver`、`OneShotPolicy`）。
- [ ] 会话级模型选择、agent/command 配置读取。
