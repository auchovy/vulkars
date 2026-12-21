// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 工具权限规则评估与待审批请求登记表；只由内核读写。

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Mutex, MutexGuard};

use protocol::id::{PermissionId, SessionId};
use protocol::message::ToolCall;
use protocol::permission::{
    PermissionEffect, PermissionReply, PermissionRequest, PermissionRule,
    PermissionSavedInfo, PermissionSavedTime, PermissionSource,
};
use serde_json::json;
use tokio::sync::oneshot;

use crate::error::KernelError;
use crate::ids;
use crate::store::{BASELINE_PROJECT_ID, SavedPermission, SessionStore};

/// 工具调用对应的权限动作与资源，与 TS 工具的 `permission.assert` 入参一致。
pub(crate) struct ToolAccess {
    pub(crate) action: String,
    pub(crate) resources: Vec<String>,
}

/// 一次权限答复：决定与拒绝时可选回传给模型的反馈文本。
#[derive(Clone, Debug)]
pub(crate) struct PermissionResolution {
    pub(crate) reply: PermissionReply,
    pub(crate) message: Option<String>,
}

/// 一次工具调用的审批句柄：事件数据与等待用户答复的接收端。
pub(crate) struct RequestHandle {
    pub(crate) request: PermissionRequest,
    pub(crate) reply: oneshot::Receiver<PermissionResolution>,
}

/// 已从挂起表移除的请求；调用方先发布答复事件，再唤醒等待中的工具。
pub(crate) struct ResolvedPermission {
    pub(crate) id: PermissionId,
    pub(crate) reply: Option<oneshot::Sender<PermissionResolution>>,
}

struct Pending {
    session_id: SessionId,
    request: PermissionRequest,
    /// 发起请求时的代理，供 `always` 保存规则后重新评估同批请求。
    agent: Option<String>,
    /// 外部 API 创建的请求没有等待方，只登记给客户端展示与答复。
    reply: Option<oneshot::Sender<PermissionResolution>>,
}

/// 供运行时重新评估的挂起请求及其代理。
pub(crate) struct PendingPermission {
    pub(crate) request: PermissionRequest,
    pub(crate) agent: Option<String>,
}

/// 挂起权限请求的登记表。
#[derive(Default)]
pub(crate) struct PermissionBroker {
    pending: Mutex<HashMap<PermissionId, Pending>>,
}

impl PermissionBroker {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(crate) fn request(
        &self,
        session_id: &SessionId,
        message_id: Option<&str>,
        agent: Option<&str>,
        call: &ToolCall,
        access: &ToolAccess,
    ) -> RequestHandle {
        let id = ids::permission_id();
        let save: Vec<String> = access
            .resources
            .iter()
            .filter(|resource| !resource.is_empty())
            .cloned()
            .collect();
        let source = message_id.map(|message_id| PermissionSource::Tool {
            message_id: message_id.to_owned(),
            id: call.id.clone(),
        });
        let request = PermissionRequest {
            id: id.clone(),
            session_id: session_id.clone(),
            action: access.action.clone(),
            resources: access.resources.clone(),
            save: (!save.is_empty()).then_some(save),
            metadata: Some(json!({ "tool_call_id": call.id })),
            source,
            message: None,
        };
        let (sender, receiver) = oneshot::channel();
        self.lock().insert(
            id,
            Pending {
                session_id: session_id.clone(),
                request: request.clone(),
                agent: agent.map(str::to_owned),
                reply: Some(sender),
            },
        );
        RequestHandle {
            request,
            reply: receiver,
        }
    }

    /// 登记外部创建的挂起请求；重复 id 视为无效请求。
    pub(crate) fn register(
        &self,
        request: PermissionRequest,
        agent: Option<String>,
    ) -> Result<PermissionRequest, KernelError> {
        let mut pending = self.lock();
        if pending.contains_key(&request.id) {
            return Err(KernelError::InvalidRequest(format!(
                "duplicate pending permission id: {}",
                request.id
            )));
        }
        pending.insert(
            request.id.clone(),
            Pending {
                session_id: request.session_id.clone(),
                request: request.clone(),
                agent,
                reply: None,
            },
        );
        Ok(request)
    }

    /// 答复指定请求；拒绝时同时移除同会话其余挂起请求。
    /// 返回被移除的请求，由调用方先广播事件再发送答复。
    pub(crate) fn reply(
        &self,
        session_id: &SessionId,
        id: &PermissionId,
        reply: PermissionReply,
    ) -> Result<Vec<ResolvedPermission>, KernelError> {
        let mut pending = self.lock();
        match pending.get(id) {
            Some(entry) if &entry.session_id == session_id => {}
            _ => return Err(KernelError::PermissionNotFound(id.clone())),
        }
        let mut ids: Vec<PermissionId> = if reply == PermissionReply::Reject {
            pending
                .iter()
                .filter(|(_, entry)| &entry.session_id == session_id)
                .map(|(request_id, _)| request_id.clone())
                .collect()
        } else {
            vec![id.clone()]
        };
        ids.sort_by(|left, right| left.as_str().cmp(right.as_str()));
        Ok(ids
            .into_iter()
            .filter_map(|request_id| {
                pending.remove(&request_id).map(|entry| ResolvedPermission {
                    id: request_id,
                    reply: entry.reply,
                })
            })
            .collect())
    }

    /// 读取属于指定会话的挂起请求；不存在或会话不匹配都按未找到处理。
    pub(crate) fn get_owned(
        &self,
        session_id: &SessionId,
        id: &PermissionId,
    ) -> Result<PermissionRequest, KernelError> {
        match self.lock().get(id) {
            Some(pending) if &pending.session_id == session_id => {
                Ok(pending.request.clone())
            }
            _ => Err(KernelError::PermissionNotFound(id.clone())),
        }
    }

    /// 列出全部挂起请求，按请求 id 升序。
    pub(crate) fn list(&self) -> Vec<PermissionRequest> {
        let mut requests: Vec<PermissionRequest> = self
            .lock()
            .values()
            .map(|pending| pending.request.clone())
            .collect();
        requests.sort_by(|left, right| {
            left.id.as_str().cmp(right.id.as_str())
        });
        requests
    }

    /// 列出某个会话的挂起请求，按请求 id 升序。
    pub(crate) fn for_session(
        &self,
        session_id: &SessionId,
    ) -> Vec<PermissionRequest> {
        self.session_requests(session_id)
            .into_iter()
            .map(|pending| pending.request)
            .collect()
    }

    /// 列出某个会话的挂起请求与发起代理，供 `always` 后重建规则。
    pub(crate) fn session_requests(
        &self,
        session_id: &SessionId,
    ) -> Vec<PendingPermission> {
        let mut requests: Vec<PendingPermission> = self
            .lock()
            .values()
            .filter(|pending| &pending.session_id == session_id)
            .map(|pending| PendingPermission {
                request: pending.request.clone(),
                agent: pending.agent.clone(),
            })
            .collect();
        requests.sort_by(|left, right| {
            left.request
                .id
                .as_str()
                .cmp(right.request.id.as_str())
        });
        requests
    }

    pub(crate) fn withdraw(&self, id: &PermissionId) {
        self.lock().remove(id);
    }

    pub(crate) fn withdraw_session(&self, session_id: &SessionId) {
        self.lock()
            .retain(|_, pending| &pending.session_id != session_id);
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<PermissionId, Pending>> {
        self.pending
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// 把存储层的已保存权限转成协议响应。
pub(crate) fn saved_info(item: SavedPermission) -> PermissionSavedInfo {
    PermissionSavedInfo {
        id: item.id,
        project_id: item.project_id,
        action: item.action,
        resource: item.resource,
        time: PermissionSavedTime {
            created: item.created_at,
            updated: item.updated_at,
        },
    }
}

/// 读取基线项目的已保存权限并转换为 `allow` 规则。
pub(crate) fn saved_rules(
    store: &dyn SessionStore,
) -> Result<Vec<PermissionRule>, KernelError> {
    Ok(store
        .permission_saved_list(Some(BASELINE_PROJECT_ID))?
        .into_iter()
        .map(|item| PermissionRule {
            action: item.action,
            resource: item.resource,
            effect: PermissionEffect::Allow,
        })
        .collect())
}

/// 按 TS `Permission.evaluate` 的规则顺序与动作语义评估一次请求。
///
/// 先只用代理规则与会话覆盖规则判断拒绝（已保存的 `allow` 不能覆盖配置拒绝），
/// 再合并已保存规则判断是否还需要询问；后匹配的规则优先，缺省为 `ask`。
pub(crate) fn evaluate(
    agent_permissions: &[PermissionRule],
    session_permissions: Option<&[PermissionRule]>,
    saved_permissions: &[PermissionRule],
    access: &ToolAccess,
) -> PermissionEffect {
    let missing = [PermissionRule {
        action: "*".to_owned(),
        resource: "*".to_owned(),
        effect: PermissionEffect::Deny,
    }];
    let agent_rules = if agent_permissions.is_empty() {
        &missing[..]
    } else {
        agent_permissions
    };
    let session_rules = session_permissions.unwrap_or_default();
    let ignore_case = ignores_case(&access.action);
    let configured = |resource: &str| {
        session_rules
            .iter()
            .rev()
            .chain(agent_rules.iter().rev())
            .find(|rule| matches_rule(rule, &access.action, resource, ignore_case))
            .map_or(PermissionEffect::Ask, |rule| rule.effect)
    };
    if access
        .resources
        .iter()
        .any(|resource| configured(resource) == PermissionEffect::Deny)
    {
        return PermissionEffect::Deny;
    }
    let effective = |resource: &str| {
        saved_permissions
            .iter()
            .rev()
            .chain(session_rules.iter().rev())
            .chain(agent_rules.iter().rev())
            .find(|rule| matches_rule(rule, &access.action, resource, ignore_case))
            .map_or(PermissionEffect::Ask, |rule| rule.effect)
    };
    if access
        .resources
        .iter()
        .any(|resource| effective(resource) == PermissionEffect::Ask)
    {
        return PermissionEffect::Ask;
    }
    PermissionEffect::Allow
}

fn matches_rule(
    rule: &PermissionRule,
    action: &str,
    resource: &str,
    ignore_case: bool,
) -> bool {
    wildcard_match(action, &rule.action, false)
        && wildcard_match(resource, &rule.resource, ignore_case)
}

/// 把工具调用映射为权限动作与资源。
pub(crate) fn tool_access(
    call: &ToolCall,
    workspace: Option<&Path>,
) -> ToolAccess {
    let action = match call.name.as_str() {
        "write" | "edit" => "edit",
        other => other,
    };
    let resources = match call.name.as_str() {
        "read" | "write" | "edit" => {
            let raw = call.arguments.get("path").and_then(|value| value.as_str());
            vec![path_resource(workspace, raw)]
        }
        "glob" | "grep" => vec![
            call.arguments
                .get("pattern")
                .and_then(|value| value.as_str())
                .unwrap_or_default()
                .to_owned(),
        ],
        "shell" => vec![
            call.arguments
                .get("command")
                .and_then(|value| value.as_str())
                .unwrap_or_default()
                .trim()
                .to_owned(),
        ],
        _ => vec![call.arguments.to_string()],
    };
    ToolAccess {
        action: action.to_owned(),
        resources,
    }
}

/// 工作目录内路径转相对路径，与 TS `FileAccess.Target.resource` 一致；
/// 无法解析的路径保留原字符串供规则判断。
fn path_resource(workspace: Option<&Path>, raw: Option<&str>) -> String {
    let Some(raw) = raw else {
        return String::new();
    };
    let Some(workspace) = workspace else {
        return raw.replace('\\', "/");
    };
    let Ok(path) = crate::tool::resolve_path(workspace, raw) else {
        return raw.replace('\\', "/");
    };
    let relative = path.strip_prefix(workspace).unwrap_or(&path);
    let text = relative.to_string_lossy().replace('\\', "/");
    if text.is_empty() {
        ".".to_owned()
    } else {
        text
    }
}

/// macOS 卷默认忽略大小写，路径类动作的规则匹配也忽略。
fn ignores_case(action: &str) -> bool {
    cfg!(target_os = "macos")
        && matches!(action, "external_directory" | "read" | "edit")
}

/// 与 TS `Wildcard.match` 一致的通配匹配：`*` 匹配任意序列，`?` 匹配单个字符。
fn wildcard_match(input: &str, pattern: &str, ignore_case: bool) -> bool {
    let ignore_case = ignore_case || cfg!(target_os = "windows");
    let input = normalize_wildcard(input, ignore_case);
    let pattern = normalize_wildcard(pattern, ignore_case);
    let (pattern, optional_tail) = match pattern.strip_suffix(" *") {
        Some(prefix) => (prefix, true),
        None => (pattern.as_str(), false),
    };
    let input_chars: Vec<char> = input.chars().collect();
    let pattern_chars: Vec<char> = pattern.chars().collect();
    match_chars(&input_chars, &pattern_chars, optional_tail)
}

fn normalize_wildcard(value: &str, ignore_case: bool) -> String {
    let replaced = value.replace('\\', "/");
    if ignore_case {
        replaced.to_lowercase()
    } else {
        replaced
    }
}

/// 末尾 ` *` 对应 TS 的 `( .*)?`：匹配空串或空格后接任意内容。
fn match_chars(input: &[char], pattern: &[char], optional_tail: bool) -> bool {
    let (n, m) = (input.len(), pattern.len());
    let mut dp = vec![vec![false; m + 1]; n + 1];
    dp[n][m] = true;
    if optional_tail {
        for (index, ch) in input.iter().enumerate() {
            if *ch == ' ' {
                dp[index][m] = true;
            }
        }
    }
    for i in (0..=n).rev() {
        for j in (0..m).rev() {
            dp[i][j] = match pattern[j] {
                '*' => dp[i][j + 1] || (i < n && dp[i + 1][j]),
                '?' => i < n && dp[i + 1][j + 1],
                ch => i < n && input[i] == ch && dp[i + 1][j + 1],
            };
        }
    }
    dp[0][0]
}
