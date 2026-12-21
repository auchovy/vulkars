import { readdirSync, readFileSync, writeFileSync } from "node:fs"
import { join } from "node:path"

const root = join(import.meta.dirname, "..", "..")
const groupsDir = join(root, "packages", "protocol", "src", "groups")

const seen = new Set()
const endpoints = []
for (const file of readdirSync(groupsDir)) {
  if (!file.endsWith(".ts")) continue
  const group = file.slice(0, -3)
  const text = readFileSync(join(groupsDir, file), "utf8")
  const re = /HttpApiEndpoint\.(get|post|patch|delete|put)\(\s*"([^"]+)",\s*"([^"]+)"/g
  for (const match of text.matchAll(re)) {
    const id = match[2]
    if (seen.has(id)) continue
    seen.add(id)
    endpoints.push({ group, method: match[1].toUpperCase(), path: match[3], id })
  }
}

const byGroup = new Map()
for (const endpoint of endpoints) {
  if (!byGroup.has(endpoint.group)) byGroup.set(endpoint.group, [])
  byGroup.get(endpoint.group).push(endpoint)
}

const api = [
  "# HTTP 接口清单",
  "",
  "来源：`packages/protocol/src/groups/*.ts`（Effect HttpApiEndpoint）。共 " +
    endpoints.length +
    " 个端点，" +
    byGroup.size +
    " 个分组。迁移到 Rust 时由 `server` crate 的 axum 路由承接，全部转成 `kernel` 命令或只读查询，不得在 `server` 内直接调用模型或外部服务。",
  "",
]
for (const group of [...byGroup.keys()].sort()) {
  api.push(`## ${group}`, "", "| 方法 | 路径 | 端点 ID |", "| --- | --- | --- |")
  for (const endpoint of byGroup.get(group)) {
    api.push(`| ${endpoint.method} | \`${endpoint.path}\` | \`${endpoint.id}\` |`)
  }
  api.push("")
}
writeFileSync(join(import.meta.dirname, "api-endpoints.md"), api.join("\n"), "utf8")

const schemaPath = join(root, "packages", "core", "src", "database", "schema.gen.ts")
const sql = readFileSync(schemaPath, "utf8")
const tables = []
for (const match of sql.matchAll(/CREATE TABLE \\?`(\w+)\\?` \(([\s\S]*?)\);/g)) {
  const cols = [...match[2].matchAll(/\\?`(\w+)\\?` ([a-z]+)/g)].map(
    (m) => `${m[1]}:${m[2]}`,
  )
  tables.push({ name: match[1], cols })
}

const schema = [
  "# SQLite 数据表",
  "",
  "来源：`packages/core/src/database/schema.gen.ts`。共 " +
    tables.length +
    " 张表、33 个索引；迁移版本见 `packages/core/src/database/migration.gen.ts`。",
  "",
]
for (const table of tables) {
  schema.push(`- \`${table.name}\` — ${table.cols.join(", ")}`)
}
writeFileSync(join(import.meta.dirname, "schema-tables.md"), schema.join("\n") + "\n", "utf8")

console.log(`endpoints=${endpoints.length} groups=${byGroup.size} tables=${tables.length}`)
