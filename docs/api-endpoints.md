# HTTP 接口清单

来源：`packages/protocol/src/groups/*.ts`（Effect HttpApiEndpoint）。共 177 个端点，35 个分组。迁移到 Rust 时由 `server` crate 的 axum 路由承接，全部转成 `kernel` 命令或只读查询，不得在 `server` 内直接调用模型或外部服务。

## agent

| 方法 | 路径 | 端点 ID |
| --- | --- | --- |
| GET | `/api/agent` | `agent.list` |
| GET | `/api/agent/:agentID` | `agent.get` |

## command

| 方法 | 路径 | 端点 ID |
| --- | --- | --- |
| GET | `/api/command` | `command.list` |

## config

| 方法 | 路径 | 端点 ID |
| --- | --- | --- |
| GET | `/api/config` | `config.get` |
| GET | `/api/config/shell` | `config.shells` |
| PATCH | `/api/experimental/config` | `config.update` |

## credential

| 方法 | 路径 | 端点 ID |
| --- | --- | --- |
| GET | `/api/credential` | `credential.list` |
| POST | `/api/credential` | `credential.create` |
| PATCH | `/api/credential/:credentialID` | `credential.update` |
| POST | `/api/credential/:credentialID/activate` | `credential.activate` |
| DELETE | `/api/credential/:credentialID` | `credential.remove` |

## debug

| 方法 | 路径 | 端点 ID |
| --- | --- | --- |
| POST | `/api/debug/heap-dump` | `debug.heapDump` |
| GET | `/api/debug/location` | `debug.location` |
| DELETE | `/api/debug/location` | `debug.location.evict` |

## diagnostics

| 方法 | 路径 | 端点 ID |
| --- | --- | --- |
| GET | `/api/experimental/diagnostics/server` | `diagnostics.server` |

## event

| 方法 | 路径 | 端点 ID |
| --- | --- | --- |
| GET | `/api/event` | `event.subscribe` |

## fleet

| 方法 | 路径 | 端点 ID |
| --- | --- | --- |
| GET | `/api/experimental/fleet/status` | `fleet.status` |
| POST | `/api/experimental/fleet/enabled` | `fleet.setEnabled` |
| POST | `/api/experimental/fleet/share` | `fleet.share` |

## form

| 方法 | 路径 | 端点 ID |
| --- | --- | --- |
| GET | `/api/form` | `form.list` |

## fs

| 方法 | 路径 | 端点 ID |
| --- | --- | --- |
| GET | `/api/fs/read/*` | `fs.read` |
| GET | `/api/fs/list` | `fs.list` |
| GET | `/api/fs/find` | `fs.find` |
| POST | `/api/experimental/fs/write` | `fs.write` |
| POST | `/api/experimental/fs/watch` | `fs.watch` |
| DELETE | `/api/experimental/fs/watch` | `fs.unwatch` |

## generate

| 方法 | 路径 | 端点 ID |
| --- | --- | --- |
| POST | `/api/experimental/generate/text` | `generate.text` |
| POST | `/api/experimental/generate` | `generate.textLegacy` |
| POST | `/api/experimental/generate/image` | `generate.image` |
| POST | `/api/experimental/generate/decisions` | `generate.decisions` |

## integration

| 方法 | 路径 | 端点 ID |
| --- | --- | --- |
| GET | `/api/integration` | `integration.list` |
| GET | `/api/integration/:integrationID` | `integration.get` |
| POST | `/api/experimental/integration/wellknown` | `integration.wellknown.add` |
| POST | `/api/integration/:integrationID/connect/key` | `integration.connect.key` |
| POST | `/api/integration/:integrationID/connect/external` | `integration.connect.external` |
| POST | `/api/integration/:integrationID/connect/oauth` | `integration.oauth.connect` |
| GET | `/api/integration/:integrationID/connect/oauth/:attemptID` | `integration.oauth.status` |
| POST | `/api/integration/:integrationID/connect/oauth/:attemptID/complete` | `integration.oauth.complete` |
| DELETE | `/api/integration/:integrationID/connect/oauth/:attemptID` | `integration.oauth.cancel` |
| POST | `/api/integration/:integrationID/connect/command` | `integration.command.connect` |
| GET | `/api/integration/:integrationID/connect/command/:attemptID` | `integration.command.status` |
| DELETE | `/api/integration/:integrationID/connect/command/:attemptID` | `integration.command.cancel` |

## job

| 方法 | 路径 | 端点 ID |
| --- | --- | --- |
| GET | `/api/experimental/job` | `job.list` |

## location

| 方法 | 路径 | 端点 ID |
| --- | --- | --- |
| GET | `/api/location` | `location.get` |
| POST | `/api/location/reload` | `location.reload` |

## mcp

| 方法 | 路径 | 端点 ID |
| --- | --- | --- |
| GET | `/api/mcp` | `mcp.list` |
| PUT | `/api/experimental/mcp/:server` | `mcp.add` |
| DELETE | `/api/experimental/mcp/:server` | `mcp.remove` |
| POST | `/api/experimental/mcp/:server/connect` | `mcp.connect` |
| POST | `/api/experimental/mcp/:server/disconnect` | `mcp.disconnect` |
| GET | `/api/mcp/resource` | `mcp.resource.catalog` |

## media

| 方法 | 路径 | 端点 ID |
| --- | --- | --- |
| GET | `/api/experimental/media/:hash` | `media.get` |

## message

| 方法 | 路径 | 端点 ID |
| --- | --- | --- |
| GET | `/api/session/:sessionID/message` | `session.messages` |

## model

| 方法 | 路径 | 端点 ID |
| --- | --- | --- |
| GET | `/api/model` | `model.list` |
| GET | `/api/model/default` | `model.default` |

## permission

| 方法 | 路径 | 端点 ID |
| --- | --- | --- |
| GET | `/api/permission/request` | `permission.request.list` |
| GET | `/api/permission/saved` | `permission.saved.list` |
| PATCH | `/api/permission/saved/:id` | `permission.saved.update` |
| DELETE | `/api/permission/saved/:id` | `permission.saved.remove` |
| POST | `/api/session/:sessionID/permission` | `session.permission.create` |
| GET | `/api/session/:sessionID/permission` | `session.permission.list` |
| GET | `/api/session/:sessionID/permission/:requestID` | `session.permission.get` |
| POST | `/api/session/:sessionID/permission/:requestID/reply` | `session.permission.reply` |

## persistent-pty

| 方法 | 路径 | 端点 ID |
| --- | --- | --- |
| GET | `/api/experimental/session/:sessionID/terminal/read` | `persistentPty.read` |
| GET | `/api/experimental/session/:sessionID/terminal` | `persistentPty.list` |
| POST | `/api/experimental/session/:sessionID/terminal` | `persistentPty.create` |
| POST | `/api/experimental/persistent-pty/shutdown` | `persistentPty.shutdown` |
| POST | `/api/experimental/persistent-pty/handoff` | `persistentPty.handoff` |
| GET | `/api/experimental/persistent-pty/:ptyID` | `persistentPty.get` |
| PUT | `/api/experimental/persistent-pty/:ptyID` | `persistentPty.update` |
| GET | `/api/experimental/persistent-pty/:ptyID/snapshot` | `persistentPty.snapshot` |
| DELETE | `/api/experimental/persistent-pty/:ptyID` | `persistentPty.remove` |
| POST | `/api/experimental/persistent-pty/:ptyID/connect-token` | `persistentPty.connectToken` |

## plugin

| 方法 | 路径 | 端点 ID |
| --- | --- | --- |
| GET | `/api/plugin` | `plugin.list` |
| GET | `/api/plugin/gui` | `plugin.gui` |
| POST | `/api/plugin/check` | `plugin.check` |
| POST | `/api/plugin/update` | `plugin.update` |
| GET | `/api/experimental/plugin/local` | `plugin.local` |
| GET | `/api/experimental/plugin/catalog` | `plugin.catalog` |
| GET | `/api/experimental/plugin/readme` | `plugin.readme` |
| POST | `/api/experimental/plugin/bundle` | `plugin.bundle` |
| POST | `/api/experimental/plugin/uninstall` | `plugin.uninstall` |
| POST | `/api/experimental/plugin/reload` | `plugin.reload` |
| POST | `/api/experimental/plugin/runtime/retry` | `plugin.runtimeRetry` |
| GET | `/api/experimental/plugin/inbox` | `plugin.inbox.list` |
| POST | `/api/experimental/plugin/inbox/publish` | `plugin.inbox.publish` |
| POST | `/api/experimental/plugin/inbox/mark` | `plugin.inbox.mark` |
| POST | `/api/experimental/plugin/inbox/delete` | `plugin.inbox.delete` |

## project

| 方法 | 路径 | 端点 ID |
| --- | --- | --- |
| POST | `/api/experimental/project` | `experimental.project.create` |
| GET | `/api/experimental/project/trashed` | `experimental.project.trashed` |
| DELETE | `/api/experimental/project/:projectID` | `experimental.project.trash` |
| POST | `/api/experimental/project/:projectID/restore` | `experimental.project.restore` |

## provider

| 方法 | 路径 | 端点 ID |
| --- | --- | --- |
| GET | `/api/provider` | `provider.list` |
| GET | `/api/provider/:providerID` | `provider.get` |
| POST | `/api/experimental/provider/models` | `provider.models` |

## pty

| 方法 | 路径 | 端点 ID |
| --- | --- | --- |
| GET | `/api/pty` | `pty.list` |
| POST | `/api/pty` | `pty.create` |
| GET | `/api/pty/:ptyID` | `pty.get` |
| PUT | `/api/pty/:ptyID` | `pty.update` |
| DELETE | `/api/pty/:ptyID` | `pty.remove` |
| POST | `/api/pty/:ptyID/connect-token` | `pty.connectToken` |

## reference

| 方法 | 路径 | 端点 ID |
| --- | --- | --- |
| GET | `/api/reference` | `reference.list` |

## rpc

| 方法 | 路径 | 端点 ID |
| --- | --- | --- |
| POST | `/api/rpc/:rpcID/:method` | `rpc.call` |

## schedule

| 方法 | 路径 | 端点 ID |
| --- | --- | --- |
| POST | `/api/experimental/schedule` | `schedule.create` |
| GET | `/api/experimental/schedule` | `schedule.list` |
| GET | `/api/experimental/schedule/:scheduleID` | `schedule.get` |
| POST | `/api/experimental/schedule/:scheduleID/pause` | `schedule.pause` |
| POST | `/api/experimental/schedule/:scheduleID/resume` | `schedule.resume` |
| DELETE | `/api/experimental/schedule/:scheduleID` | `schedule.delete` |

## search

| 方法 | 路径 | 端点 ID |
| --- | --- | --- |
| GET | `/api/experimental/search/messages` | `search.messages` |

## server

| 方法 | 路径 | 端点 ID |
| --- | --- | --- |
| GET | `/api/info` | `server.info` |
| POST | `/api/pair` | `server.pair` |

## session

| 方法 | 路径 | 端点 ID |
| --- | --- | --- |
| GET | `/api/session` | `session.list` |
| GET | `/api/experimental/session/stats` | `session.stats` |
| GET | `/api/experimental/session/:sessionID/assembly` | `session.assembly` |
| POST | `/api/session` | `session.create` |
| POST | `/api/experimental/session/import` | `session.import` |
| GET | `/api/experimental/session/:sessionID/export` | `session.export` |
| GET | `/api/session/active` | `session.active` |
| GET | `/api/session/:sessionID` | `session.get` |
| DELETE | `/api/session/:sessionID` | `session.remove` |
| POST | `/api/session/:sessionID/trash` | `session.trash` |
| POST | `/api/session/:sessionID/restore` | `session.restore` |
| POST | `/api/session/:sessionID/fork` | `session.fork` |
| POST | `/api/session/:sessionID/agent` | `session.switchAgent` |
| POST | `/api/session/:sessionID/model` | `session.switchModel` |
| PATCH | `/api/session/:sessionID` | `session.update` |
| POST | `/api/session/:sessionID/move` | `session.move` |
| POST | `/api/session/:sessionID/prompt` | `session.prompt` |
| POST | `/api/session/:sessionID/command` | `session.command` |
| POST | `/api/experimental/session/:sessionID/skill` | `session.skill` |
| POST | `/api/session/:sessionID/synthetic` | `session.synthetic` |
| POST | `/api/session/:sessionID/shell` | `session.shell` |
| POST | `/api/session/:sessionID/compact` | `session.compact` |
| POST | `/api/experimental/session/:sessionID/wait` | `session.wait` |
| GET | `/api/experimental/session/:sessionID/context/window` | `session.contextWindow` |
| POST | `/api/experimental/session/:sessionID/context/advance` | `session.advanceContext` |
| POST | `/api/session/:sessionID/revert/stage` | `session.revert.stage` |
| DELETE | `/api/session/:sessionID/revert` | `session.revert.clear` |
| POST | `/api/session/:sessionID/revert/commit` | `session.revert.commit` |
| GET | `/api/session/:sessionID/context` | `session.context` |
| GET | `/api/session/:sessionID/diff` | `session.diff` |
| GET | `/api/session/:sessionID/inbox` | `session.inbox.list` |
| DELETE | `/api/session/:sessionID/inbox/:inboxID` | `session.inbox.cancel` |
| PATCH | `/api/session/:sessionID/inbox/:inboxID` | `session.inbox.update` |
| GET | `/api/experimental/session/:sessionID/instructions/entries` | `session.instructions.entry.list` |
| PUT | `/api/experimental/session/:sessionID/instructions/entries/:key` | `session.instructions.entry.put` |
| DELETE | `/api/experimental/session/:sessionID/instructions/entries/:key` | `session.instructions.entry.remove` |
| POST | `/api/session/:sessionID/generate` | `session.generate` |
| GET | `/api/experimental/session/:sessionID/log` | `session.log` |
| POST | `/api/session/:sessionID/interrupt` | `session.interrupt` |
| POST | `/api/session/:sessionID/background` | `session.background` |
| GET | `/api/session/:sessionID/message/:messageID` | `session.message` |
| GET | `/api/session/:sessionID/form` | `session.form.list` |
| POST | `/api/session/:sessionID/form` | `session.form.create` |
| GET | `/api/session/:sessionID/form/:formID` | `session.form.get` |
| POST | `/api/session/:sessionID/form/:formID/reply` | `session.form.reply` |
| DELETE | `/api/session/:sessionID/form/:formID` | `session.form.cancel` |
| PUT | `/api/session/:sessionID/environment` | `session.environment` |
| POST | `/api/session/:sessionID/view` | `session.view` |

## shell

| 方法 | 路径 | 端点 ID |
| --- | --- | --- |
| GET | `/api/shell` | `shell.list` |
| POST | `/api/shell` | `shell.create` |
| GET | `/api/shell/:id` | `shell.get` |
| GET | `/api/shell/:id/output` | `shell.output` |
| DELETE | `/api/shell/:id` | `shell.remove` |

## skill

| 方法 | 路径 | 端点 ID |
| --- | --- | --- |
| GET | `/api/skill` | `skill.list` |
| GET | `/api/experimental/skill/local` | `skill.local` |

## vcs

| 方法 | 路径 | 端点 ID |
| --- | --- | --- |
| POST | `/api/vcs/init` | `vcs.init` |
| GET | `/api/vcs` | `vcs.get` |
| GET | `/api/vcs/base` | `vcs.base` |
| GET | `/api/vcs/status` | `vcs.status` |
| GET | `/api/vcs/branch` | `vcs.branch.list` |
| GET | `/api/vcs/diff` | `vcs.diff` |

## voice

| 方法 | 路径 | 端点 ID |
| --- | --- | --- |
| GET | `/api/experimental/voice/models` | `voice.models` |
| POST | `/api/experimental/voice/session` | `voice.session` |

## websearch

| 方法 | 路径 | 端点 ID |
| --- | --- | --- |
| GET | `/api/websearch/provider` | `websearch.providers` |
| POST | `/api/websearch` | `websearch.query` |
