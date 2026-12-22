// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 首页会话列表模型（对应 Electron `packages/app/src/home/sessions/`）。
//!
//! 纯逻辑：索引保留与合并、记录构建、搜索过滤、置顶排序、日期分组、
//! 归档/打开策略以及列表加载状态机。界面只读取这里派生的结果。

use std::collections::BTreeMap;

use super::model::{LocalProject, get_filename, path_key, same_directory, session_label};

pub const HOME_V2_SESSION_PAGE_LIMIT: usize = 5_000;
pub const HOME_SESSION_LIMIT: usize = 64;
pub const SESSION_RECENT_LIMIT: usize = 50;
/// 近期窗口：4 小时（毫秒）。
pub const SESSION_RECENT_WINDOW: i64 = 4 * 60 * 60 * 1000;
pub const HOME_SESSION_INDEX_LIMIT: usize = HOME_SESSION_LIMIT + SESSION_RECENT_LIMIT;

/// 首页会话条目（对应客户端 `SessionInfo` 的首页子集）。
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct HomeSession {
    pub id: String,
    pub project_id: Option<String>,
    pub title: Option<String>,
    pub directory: String,
    pub created: i64,
    pub updated: Option<i64>,
    /// 最近一次运行停止的时间；没有运行过时回退到 `updated`。
    pub idle: Option<i64>,
    pub archived: Option<i64>,
    pub parent_id: Option<String>,
    pub subagent: bool,
    /// 服务端标记的置顶状态（仅用于回写比对）。
    pub pinned: bool,
}

impl HomeSession {
    pub fn activity_time(&self) -> i64 {
        self.updated.unwrap_or(self.created)
    }

    pub fn is_visible_root(&self) -> bool {
        !self.subagent && self.parent_id.is_none() && self.archived.is_none()
    }
}

/// 过滤子会话与已归档会话。
pub fn parse_home_session_index(sessions: &[HomeSession]) -> Vec<HomeSession> {
    sessions
        .iter()
        .filter(|session| session.is_visible_root())
        .cloned()
        .collect()
}

/// 合并远端索引与本地已知会话：本地覆盖远端，按 id 去重，再过滤不可见项。
pub fn merge_home_session_index(
    fetched: &[HomeSession],
    known: &[HomeSession],
) -> Vec<HomeSession> {
    let mut by_id: BTreeMap<&str, &HomeSession> = BTreeMap::new();
    for session in fetched.iter().chain(known.iter()) {
        by_id.insert(session.id.as_str(), session);
    }
    let merged: Vec<HomeSession> = by_id.into_values().cloned().collect();
    parse_home_session_index(&merged)
}

/// 每个目录保留最新 `limit` 条，并把超出部分中仍在近期窗口内的会话保留在尾部。
pub fn retain_home_sessions(sessions: &[HomeSession], limit: usize, now: i64) -> Vec<HomeSession> {
    let mut groups: Vec<(String, Vec<HomeSession>)> = Vec::new();
    for session in sessions {
        let key = path_key(&session.directory);
        match groups.iter_mut().find(|(existing, _)| *existing == key) {
            Some((_, items)) => items.push(session.clone()),
            None => groups.push((key, vec![session.clone()])),
        }
    }

    groups
        .into_iter()
        .flat_map(|(_, mut items)| {
            items.sort_by(compare_session_time);
            let tail: Vec<HomeSession> = items
                .iter()
                .skip(limit)
                .filter(|session| session.activity_time() > now - SESSION_RECENT_WINDOW)
                .take(SESSION_RECENT_LIMIT)
                .cloned()
                .collect();
            items.truncate(limit);
            items.extend(tail);
            items
        })
        .collect()
}

/// 更新时间倒序；时间相同按 id 正序，保证结果稳定。
pub fn compare_session_time(a: &HomeSession, b: &HomeSession) -> std::cmp::Ordering {
    b.activity_time()
        .cmp(&a.activity_time())
        .then_with(|| a.id.cmp(&b.id))
}

pub fn session_place(session: &HomeSession) -> i64 {
    session.idle.unwrap_or_else(|| session.activity_time())
}

/// 按项目内停靠位置排序：最近停止的排在最前，相同位置回退到活动时间。
pub fn order_by_session_place(mut sessions: Vec<HomeSession>) -> Vec<HomeSession> {
    sessions.sort_by(|a, b| {
        session_place(b)
            .cmp(&session_place(a))
            .then_with(|| compare_session_time(a, b))
    });
    sessions
}

/// 项目头像的定位信息：目录末段 + 分支。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HomeSessionLocation {
    pub worktree: String,
    pub branch: Option<String>,
}

pub fn home_session_location(directory: &str, branch: Option<&str>) -> HomeSessionLocation {
    let name = get_filename(directory);
    HomeSessionLocation {
        worktree: if name.is_empty() {
            directory.to_string()
        } else {
            name.to_string()
        },
        branch: branch.map(str::to_string),
    }
}

/// 会话所属项目：先按目录/沙箱匹配，再按项目 ID 匹配。
pub fn home_project_for_session<'a>(
    session: &HomeSession,
    projects: &'a [LocalProject],
) -> Option<&'a LocalProject> {
    let directory = path_key(&session.directory);
    projects
        .iter()
        .find(|project| {
            path_key(&project.worktree) == directory
                || project
                    .sandboxes
                    .iter()
                    .any(|sandbox| path_key(sandbox) == directory)
        })
        .or_else(|| {
            session.project_id.as_deref().and_then(|id| {
                projects
                    .iter()
                    .find(|project| project.id.as_deref() == Some(id))
            })
        })
}

/// 首页展示记录：会话、所属项目与项目显示名。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HomeSessionRecord {
    pub session: HomeSession,
    pub project: LocalProject,
    pub project_name: String,
}

/// 构建首页记录。`project_directories` 为 `Some` 时按选中项目的目录过滤并
/// 改用停靠位置排序；`resolve_project` 模拟服务端上下文里的项目解析。
pub fn build_home_session_records(
    sessions: &[HomeSession],
    project_directories: Option<&[String]>,
    projects: &[LocalProject],
    resolve_project: Option<&dyn Fn(&HomeSession) -> Option<LocalProject>>,
) -> Vec<HomeSessionRecord> {
    let directories = project_directories.map(|selected| {
        selected
            .iter()
            .map(|directory| path_key(directory))
            .collect::<Vec<_>>()
    });
    let filtered: Vec<HomeSession> = match &directories {
        Some(directories) => sessions
            .iter()
            .filter(|session| directories.contains(&path_key(&session.directory)))
            .cloned()
            .collect(),
        None => sessions.to_vec(),
    };

    let mut unique: BTreeMap<&str, &HomeSession> = BTreeMap::new();
    for session in &filtered {
        unique.insert(session.id.as_str(), session);
    }
    let mut sorted: Vec<HomeSession> = unique.into_values().cloned().collect();
    sorted.sort_by(compare_session_time);
    let ordered = if directories.is_some() {
        order_by_session_place(sorted)
    } else {
        sorted
    };

    ordered
        .into_iter()
        .map(|session| {
            let project = resolve_project
                .and_then(|resolve| resolve(&session))
                .or_else(|| home_project_for_session(&session, projects).cloned())
                .unwrap_or_else(|| LocalProject {
                    id: session.project_id.clone(),
                    worktree: session.directory.clone(),
                    server_key: String::new(),
                    ..Default::default()
                });
            let project_name = project.display_name().to_string();
            HomeSessionRecord {
                session,
                project,
                project_name,
            }
        })
        .collect()
}

pub fn home_session_search_key(record: &HomeSessionRecord) -> String {
    format!(
        "{}:{}",
        path_key(&record.session.directory),
        record.session.id
    )
}

/// 置顶会话 ID 列表：最新置顶排在最前。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PinnedSessions {
    ids: Vec<String>,
}

impl PinnedSessions {
    pub fn from_ids(ids: Vec<String>) -> Self {
        Self { ids }
    }

    pub fn ids(&self) -> &[String] {
        &self.ids
    }

    pub fn is_pinned(&self, session_id: &str) -> bool {
        self.ids.iter().any(|id| id == session_id)
    }

    pub fn toggle(&mut self, session_id: &str) {
        if self.is_pinned(session_id) {
            self.ids.retain(|id| id != session_id);
        } else {
            self.ids.insert(0, session_id.to_string());
        }
    }

    pub fn remove(&mut self, session_ids: &[String]) {
        self.ids
            .retain(|id| !session_ids.iter().any(|removed| removed == id));
    }
}

/// 置顶行越过数量上限并保持置顶顺序，其余行按原顺序补足。
pub fn merge_pinned_records(
    records: &[HomeSessionRecord],
    pinned_ids: &[String],
    limit: usize,
) -> Vec<HomeSessionRecord> {
    let promoted: Vec<HomeSessionRecord> = pinned_ids
        .iter()
        .filter_map(|id| records.iter().find(|item| &item.session.id == id).cloned())
        .collect();
    let mut merged = promoted;
    merged.extend(
        records
            .iter()
            .filter(|record| !pinned_ids.iter().any(|id| id == &record.session.id))
            .cloned(),
    );
    merged.truncate(limit);
    merged
}

/// 一个日期分组。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HomeSessionGroupId {
    Pinned,
    Today,
    Yesterday,
    Older,
}

impl HomeSessionGroupId {
    pub fn key(self) -> &'static str {
        match self {
            HomeSessionGroupId::Pinned => "pinned",
            HomeSessionGroupId::Today => "today",
            HomeSessionGroupId::Yesterday => "yesterday",
            HomeSessionGroupId::Older => "older",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HomeSessionGroup {
    pub id: HomeSessionGroupId,
    pub title: String,
    pub sessions: Vec<HomeSessionRecord>,
}

/// 本地日序号（`年*10000 + 月*100 + 日`，按 UTC 日历划分）。
///
/// 用整数键比较即可判断“今天/昨天”，避免引入时区依赖。
pub fn local_day(timestamp_ms: i64) -> i64 {
    let days = timestamp_ms.div_euclid(86_400_000);
    let (year, month, day) = civil_from_days(days);
    year * 10_000 + month * 100 + day
}

/// 由 Unix 天数换算公历日期（Howard Hinnant 的 `civil_from_days` 算法）。
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// 按 `pinned / today / yesterday / older` 分组；无今天和昨天时“更早”
/// 使用「最近会话」标题（对应 `sidebar.project.recentSessions`）。
pub fn group_sessions(
    records: &[HomeSessionRecord],
    pinned_ids: &[String],
    today: i64,
    yesterday: i64,
) -> Vec<HomeSessionGroup> {
    let is_pinned =
        |record: &HomeSessionRecord| pinned_ids.iter().any(|id| id == &record.session.id);
    let pinned: Vec<HomeSessionRecord> = records
        .iter()
        .filter(|record| is_pinned(record))
        .cloned()
        .collect();
    let today_sessions: Vec<HomeSessionRecord> = records
        .iter()
        .filter(|record| !is_pinned(record))
        .filter(|record| local_day(record.session.activity_time()) == today)
        .cloned()
        .collect();
    let yesterday_sessions: Vec<HomeSessionRecord> = records
        .iter()
        .filter(|record| !is_pinned(record))
        .filter(|record| local_day(record.session.activity_time()) == yesterday)
        .cloned()
        .collect();
    let older_sessions: Vec<HomeSessionRecord> = records
        .iter()
        .filter(|record| !is_pinned(record))
        .filter(|record| {
            let value = local_day(record.session.activity_time());
            value != today && value != yesterday
        })
        .cloned()
        .collect();

    let older_title = if today_sessions.is_empty() && yesterday_sessions.is_empty() {
        "最近会话"
    } else {
        "更早"
    };

    [
        (HomeSessionGroupId::Pinned, "已置顶", pinned),
        (HomeSessionGroupId::Today, "今天", today_sessions),
        (HomeSessionGroupId::Yesterday, "昨天", yesterday_sessions),
        (HomeSessionGroupId::Older, older_title, older_sessions),
    ]
    .into_iter()
    .filter(|(_, _, sessions)| !sessions.is_empty())
    .map(|(id, title, sessions)| HomeSessionGroup {
        id,
        title: title.to_string(),
        sessions,
    })
    .collect()
}

/// 会话列表加载状态机（对应 `sessions/machine.ts`）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HomeSessionsState {
    Loading,
    Ready { count: usize },
    Empty,
    Error { message: String, count: usize },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HomeSessionsEvent {
    Refresh,
    Loaded { count: usize },
    Failed { message: String },
    Reset,
}

/// 刷新保留用户正在阅读的内容，只有首次加载才清空列表。
pub fn transition_home_sessions(
    state: HomeSessionsState,
    event: HomeSessionsEvent,
) -> HomeSessionsState {
    match event {
        HomeSessionsEvent::Refresh => match state {
            HomeSessionsState::Ready { .. } | HomeSessionsState::Error { .. } => state,
            _ => HomeSessionsState::Loading,
        },
        HomeSessionsEvent::Loaded { count } => {
            if count > 0 {
                HomeSessionsState::Ready { count }
            } else {
                HomeSessionsState::Empty
            }
        }
        HomeSessionsEvent::Failed { message } => {
            let count = match state {
                HomeSessionsState::Ready { count } | HomeSessionsState::Error { count, .. } => {
                    count
                }
                _ => 0,
            };
            HomeSessionsState::Error { message, count }
        }
        HomeSessionsEvent::Reset => HomeSessionsState::Loading,
    }
}

/// 列表状态机宿主：屏幕状态只通过 `dispatch` 推进。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HomeSessionsMachine {
    pub state: HomeSessionsState,
}

impl Default for HomeSessionsMachine {
    fn default() -> Self {
        Self {
            state: HomeSessionsState::Loading,
        }
    }
}

impl HomeSessionsMachine {
    pub fn dispatch(&mut self, event: HomeSessionsEvent) -> &HomeSessionsState {
        self.state = transition_home_sessions(self.state.clone(), event);
        &self.state
    }
}

/// 会话搜索：按标题与项目名过滤；精确命中的会话若不在列表里则置顶。
pub fn filter_home_sessions<'a>(
    records: &'a [HomeSessionRecord],
    query: &str,
    exact: Option<&'a HomeSessionRecord>,
) -> Vec<&'a HomeSessionRecord> {
    let value = query.trim().to_lowercase();
    if value.is_empty() {
        return Vec::new();
    }
    let filtered: Vec<&HomeSessionRecord> = records
        .iter()
        .filter(|record| {
            let haystack = format!(
                "{} {}",
                session_label(record.session.title.as_deref()),
                record.project_name
            )
            .to_lowercase();
            haystack.contains(&value)
        })
        .collect();
    let exact = exact.filter(|record| {
        !filtered
            .iter()
            .any(|item| item.session.id == record.session.id)
    });
    match exact {
        Some(record) => std::iter::once(record).chain(filtered).collect(),
        None => filtered,
    }
}

/// 首页搜索框占位文案：优先选中项目名，其次多服务器时的当前服务器名。
pub fn search_placeholder(project_name: Option<&str>, server_label: Option<&str>) -> String {
    match (project_name, server_label) {
        (Some(project), _) if !project.is_empty() => format!("在 {project} 中搜索会话"),
        (None, Some(server)) if !server.is_empty() => format!("在 {server} 中搜索会话"),
        _ => "搜索会话".to_string(),
    }
}

/// 搜索移动：返回下一个高亮项的记录键（越界时循环）。
pub fn next_search_key(
    records: &[HomeSessionRecord],
    active: &str,
    delta: isize,
) -> Option<String> {
    if records.is_empty() {
        return None;
    }
    let index = records
        .iter()
        .position(|record| home_session_search_key(record) == active);
    let base = index.map_or(0, |index| index as isize);
    let len = records.len() as isize;
    let next = (base + delta).rem_euclid(len) as usize;
    Some(home_session_search_key(&records[next]))
}

pub fn looks_like_session_id(value: &str) -> bool {
    value.len() > 20 && value.starts_with("ses_")
}

/// 点击打开策略：中键始终后台打开；macOS 用 Cmd、其他平台用 Ctrl，且不与
/// Shift/Alt/另一修饰键组合。
pub fn should_open_session_in_background(
    button: u8,
    mac: bool,
    meta: bool,
    ctrl: bool,
    shift: bool,
    alt: bool,
) -> bool {
    if button == 1 {
        return true;
    }
    if button != 0 || shift || alt {
        return false;
    }
    if mac { meta && !ctrl } else { ctrl && !meta }
}

/// 重命名计划：空白或与原标题相同返回 `None`（无需请求）。
pub fn plan_session_rename(title: &str, current: Option<&str>) -> Option<String> {
    let next = title.trim();
    if next.is_empty() || next == session_label(current) {
        return None;
    }
    Some(next.to_string())
}

/// 会话操作声明的副作用：界面把点击转成计划，驱动层负责实际请求。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HomeSessionEffect {
    Open {
        session_id: String,
        directory: String,
        background: bool,
    },
    Archive {
        session_id: String,
        directory: String,
    },
    Unarchive {
        session_id: String,
    },
    Rename {
        session_id: String,
        title: String,
    },
    Remove {
        session_id: String,
    },
    Delete {
        session_id: String,
        directory: String,
    },
}

/// 归档计划：成功移除会话（含待清理的标签通知）。
pub struct HomeSessionArchivePlan {
    pub effect: HomeSessionEffect,
    pub session_ids: Vec<String>,
}

pub fn plan_archive_session(
    session: &HomeSession,
    descendants: &[String],
) -> HomeSessionArchivePlan {
    let mut session_ids = vec![session.id.clone()];
    session_ids.extend(descendants.iter().cloned());
    HomeSessionArchivePlan {
        effect: HomeSessionEffect::Archive {
            session_id: session.id.clone(),
            directory: session.directory.clone(),
        },
        session_ids,
    }
}

pub fn plan_open_session(session: &HomeSession, background: bool) -> HomeSessionEffect {
    HomeSessionEffect::Open {
        session_id: session.id.clone(),
        directory: session.directory.clone(),
        background,
    }
}

pub fn plan_delete_session(
    session: &HomeSession,
    descendants: &[String],
) -> Vec<HomeSessionEffect> {
    let mut effects = vec![HomeSessionEffect::Remove {
        session_id: session.id.clone(),
    }];
    effects.extend(descendants.iter().map(|id| HomeSessionEffect::Remove {
        session_id: id.clone(),
    }));
    effects.push(HomeSessionEffect::Delete {
        session_id: session.id.clone(),
        directory: session.directory.clone(),
    });
    effects
}

/// 从当前记录里移除指定会话（归档/删除后的乐观更新）。
pub fn remove_session_records(
    records: &mut Vec<HomeSessionRecord>,
    session_ids: &[String],
) -> Vec<HomeSessionRecord> {
    let removed: Vec<HomeSessionRecord> = records
        .iter()
        .filter(|record| session_ids.iter().any(|id| id == &record.session.id))
        .cloned()
        .collect();
    records.retain(|record| !session_ids.iter().any(|id| id == &record.session.id));
    removed
}

/// 本机会话树后代 ID（按父链接展开，不含根自身）。
pub fn session_tree_descendants(sessions: &[HomeSession], root_id: &str) -> Vec<String> {
    let mut result = Vec::new();
    let mut frontier = vec![root_id.to_string()];
    while let Some(parent) = frontier.pop() {
        for session in sessions {
            if session.parent_id.as_deref() == Some(parent.as_str())
                && !result.iter().any(|id| id == &session.id)
                && session.id != root_id
            {
                result.push(session.id.clone());
                frontier.push(session.id.clone());
            }
        }
    }
    result
}

/// 检查两个目录是否位于同一路径键；供界面快速比较项目目录。
pub fn session_matches_directory(session: &HomeSession, directory: &str) -> bool {
    same_directory(&session.directory, directory)
}
