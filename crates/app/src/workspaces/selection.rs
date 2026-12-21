// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 工作区路径选择策略与创建校验（对应
//! `packages/app/src/workspaces/selection/domain.ts`、`selection/policy.ts` 与
//! `workspaces/create.ts`）。
//!
//! 这里不依赖任何 GPUI 类型，只提供纯逻辑：目录/文件选择器的条目映射、
//! 路径规范化与导航、创建 worktree 前的输入校验。

use super::paths::get_filename;

/// 选择器模式：选目录或选文件。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PickerMode {
    Directory,
    File,
}

/// 选择器树里的条目类型。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PickerNodeKind {
    File,
    Directory,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PickerNode {
    pub name: String,
    pub kind: PickerNodeKind,
}

impl PickerNode {
    pub fn file(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            kind: PickerNodeKind::File,
        }
    }

    pub fn directory(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            kind: PickerNodeKind::Directory,
        }
    }
}

/// 目录/文件选择器的策略对象：对应 TS 的 `pickerMode` 返回值。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PickerPolicy {
    pub mode: PickerMode,
    pub include_files: bool,
    pub base: Option<String>,
}

impl PickerPolicy {
    pub fn file(base: Option<&str>) -> Self {
        Self {
            mode: PickerMode::File,
            include_files: true,
            base: base.map(String::from),
        }
    }

    pub fn directory() -> Self {
        Self {
            mode: PickerMode::Directory,
            include_files: false,
            base: None,
        }
    }

    pub fn for_mode(mode: PickerMode, base: Option<&str>) -> Self {
        match mode {
            PickerMode::File => Self::file(base),
            PickerMode::Directory => Self::directory(),
        }
    }

    /// 把当前目录的子节点转成相对路径条目；目录模式过滤掉文件。
    pub fn entries(&self, parent: &str, nodes: &[PickerNode]) -> Vec<String> {
        let visible = nodes
            .iter()
            .filter(|node| self.include_files || node.kind == PickerNodeKind::Directory)
            .cloned()
            .collect::<Vec<_>>();
        tree_entries(parent, &visible)
    }

    /// 目录树导航是否停留在允许的根目录内。
    pub fn navigation(&self, path: &str) -> Option<String> {
        match self.mode {
            PickerMode::File => {
                if tree_path_within(self.base.as_deref(), path) {
                    Some(path.to_string())
                } else {
                    None
                }
            }
            PickerMode::Directory => Some(path.to_string()),
        }
    }

    /// 选择结果的最终路径；目录模式在未选中时回退到当前根。
    pub fn result(&self, root: &str, selected: &str, valid: bool) -> Option<String> {
        match self.mode {
            PickerMode::File => {
                if selected.is_empty() {
                    None
                } else {
                    Some(selected.to_string())
                }
            }
            PickerMode::Directory => {
                if !valid {
                    return None;
                }
                if !selected.is_empty() {
                    return Some(selected.to_string());
                }
                if root.is_empty() {
                    return None;
                }
                Some(native_picker_path(root))
            }
        }
    }

    /// 把树里的选中项换算成对外返回的路径。文件模式返回相对 `base` 的路径，
    /// 目录模式只在选中目录时返回原生的绝对路径。
    pub fn selection(&self, root: &str, path: &str) -> Option<String> {
        match self.mode {
            PickerMode::File => {
                if !tree_path_within(self.base.as_deref(), root) {
                    return None;
                }
                selected_tree_path(root, path, PickerMode::File, self.base.as_deref())
            }
            PickerMode::Directory => {
                selected_tree_path(root, path, PickerMode::Directory, None)
            }
        }
    }
}

/// 目录选择器采用原生弹窗还是服务器目录树。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DirectoryPickerKind {
    Native,
    Server,
}

/// 桌面客户端连接本地服务器时走原生目录选择，其余情况走服务器目录树。
pub fn directory_picker_kind(is_desktop: bool, is_local_server: bool) -> DirectoryPickerKind {
    if is_desktop && is_local_server {
        DirectoryPickerKind::Native
    } else {
        DirectoryPickerKind::Server
    }
}

/// 按父目录与子节点名拼出文件树路径；目录带尾斜杠。
pub fn tree_entries(parent: &str, nodes: &[PickerNode]) -> Vec<String> {
    let prefix = parent.trim_matches('/');
    nodes
        .iter()
        .map(|node| {
            let path = if prefix.is_empty() {
                node.name.clone()
            } else {
                format!("{prefix}/{}", node.name)
            };
            if node.kind == PickerNodeKind::Directory {
                format!("{path}/")
            } else {
                path
            }
        })
        .collect()
}

/// 把搜索框输入换算成相对于当前根目录的查询串。
pub fn picker_file_search_query(root: &str, input: &str, home: &str) -> String {
    let value = expand_tilde(input.replace('\\', "/").as_str(), home);
    let value = value.trim_end_matches('/').to_string();
    let base = root.replace('\\', "/");
    let base = base.trim_end_matches('/').to_string();

    if value == base {
        return String::new();
    }
    if let Some(rest) = value.strip_prefix(&format!("{base}/")) {
        return rest.to_string();
    }
    value
}

/// 把输入框里的绝对或相对路径解析成规范化的绝对路径。
pub fn picker_absolute_input(input: &str, home: &str, current: &str) -> String {
    let home = normalize_picker_drive(home);
    let value = expand_tilde_with(&normalize_picker_drive(input), &home);
    picker_absolute_path(&value, current)
}

/// 相对路径拼到 `current` 后规范化。
pub fn picker_absolute_path(input: &str, current: &str) -> String {
    let value = normalize_picker_drive(input);
    let absolute = if picker_root(&value).is_empty() {
        join_picker_path(Some(current), &value)
    } else {
        value
    };
    canonical_picker_path(&absolute)
}

/// 路径是否位于 `base` 之内。
pub fn tree_path_within(base: Option<&str>, path: &str) -> bool {
    picker_relative_path(base, path).is_some()
}

/// 解析 `.`、`..` 并去除重复分隔符后的规范路径。
pub fn canonical_picker_path(path: &str) -> String {
    let value = normalize_picker_drive(path);
    let root = picker_root(&value);
    let parts = value[root.len()..].split('/');
    let mut resolved: Vec<&str> = Vec::new();
    for part in parts {
        match part {
            "" | "." => {}
            ".." => {
                resolved.pop();
            }
            other => resolved.push(other),
        }
    }
    join_picker_path(Some(&root), &resolved.join("/"))
}

/// `path` 相对 `base` 的路径；不在其内部时返回 `None`。
/// Windows 盘符与 UNC 根路径按不区分大小写比较。
pub fn picker_relative_path(base: Option<&str>, path: &str) -> Option<String> {
    let base = base?;
    if base.is_empty() {
        return None;
    }
    let root_path = canonical_picker_path(base);
    let target_path = canonical_picker_path(path);
    let insensitive = is_windows_root(&root_path) || root_path.starts_with("//");
    let root = if insensitive {
        root_path.to_lowercase()
    } else {
        root_path.clone()
    };
    let target = if insensitive {
        target_path.to_lowercase()
    } else {
        target_path.clone()
    };

    if target == root {
        return Some(String::new());
    }
    let prefix = if root.ends_with('/') {
        root
    } else {
        format!("{root}/")
    };
    if !target.starts_with(&prefix) {
        return None;
    }
    Some(target_path[prefix.len()..].to_string())
}

/// 建议列表只保留与当前输入对应的结果，除非仍在加载。
pub fn current_picker_suggestions<'a, T>(
    result: Option<(&str, &'a [T])>,
    query: &str,
    loading: bool,
) -> &'a [T] {
    match result {
        Some((result_query, items)) if result_query == query || loading => items,
        _ => &[],
    }
}

/// 异步导航请求号是否仍是当前请求。
pub fn active_tree_navigation(request: u64, current: u64) -> bool {
    request == current
}

/// 循环列表里的下一个建议下标。
pub fn next_suggestion_index(current: i64, delta: i64, count: i64) -> i64 {
    if count == 0 {
        return -1;
    }
    (current + delta + count).rem_euclid(count)
}

/// 拼出树内路径对应的绝对路径。
pub fn absolute_tree_path(root: &str, path: &str) -> String {
    let base = trim_picker_path(root);
    let relative = path.replace('\\', "/");
    let relative = relative.trim_matches('/');

    if relative.is_empty() {
        return if base.is_empty() {
            "/".to_string()
        } else {
            base
        };
    }
    if base.is_empty() || base == "/" {
        return format!("/{relative}");
    }
    if base.ends_with('/') {
        return format!("{base}{relative}");
    }
    format!("{base}/{relative}")
}

/// 把树里的选中路径换算成结果；规则与 TS `selectedTreePath` 一致。
pub fn selected_tree_path(
    root: &str,
    path: &str,
    mode: PickerMode,
    base: Option<&str>,
) -> Option<String> {
    let is_directory = path.ends_with('/');
    match mode {
        PickerMode::File => {
            if is_directory {
                return None;
            }
            let Some(base) = base else {
                return Some(path.to_string());
            };
            let absolute = absolute_tree_path(root, path);
            picker_relative_path(Some(base), &absolute)
        }
        PickerMode::Directory => {
            if is_directory {
                Some(native_picker_path(&absolute_tree_path(root, path)))
            } else {
                None
            }
        }
    }
}

/// 清除控制字符并对输入做单行化与去空白处理。
pub fn clean_picker_input(value: &str) -> String {
    let first = value.lines().next().unwrap_or("");
    first
        .chars()
        .filter(|ch| !ch.is_control() && *ch != '\u{007f}')
        .collect::<String>()
        .trim()
        .to_string()
}

/// 统一斜杠并压缩重复分隔符（UNC 前缀 `//` 保留）。
pub fn normalize_picker_path(input: &str) -> String {
    let value = input.replace('\\', "/");
    if value.starts_with("//") && !value.starts_with("///") {
        let rest = collapse_slashes(&value[2..]);
        return format!("//{rest}");
    }
    collapse_slashes(&value)
}

fn collapse_slashes(value: &str) -> String {
    let mut result = String::with_capacity(value.len());
    let mut previous_slash = false;
    for ch in value.chars() {
        if ch == '/' {
            if !previous_slash {
                result.push(ch);
            }
            previous_slash = true;
        } else {
            result.push(ch);
            previous_slash = false;
        }
    }
    result
}

/// 盘符后没有斜杠时补上 `/`。
pub fn normalize_picker_drive(input: &str) -> String {
    let value = normalize_picker_path(input);
    let chars: Vec<char> = value.chars().collect();
    if chars.len() == 2 && chars[0].is_ascii_alphabetic() && chars[1] == ':' {
        return format!("{value}/");
    }
    value
}

/// 去掉尾斜杠，但保留根目录本身。
pub fn trim_picker_path(input: &str) -> String {
    let value = normalize_picker_drive(input);
    if value == "/" || value == "//" || is_drive_root(&value) {
        return value;
    }
    value.trim_end_matches('/').to_string()
}

fn is_drive_root(value: &str) -> bool {
    let chars: Vec<char> = value.chars().collect();
    chars.len() == 3 && chars[0].is_ascii_alphabetic() && chars[1] == ':' && chars[2] == '/'
}

/// 拼接根路径与相对路径。
pub fn join_picker_path(base: Option<&str>, relative: &str) -> String {
    let root = trim_picker_path(base.unwrap_or(""));
    let path = trim_picker_path(relative);
    let path = path.trim_start_matches('/');

    if root.is_empty() {
        return path.to_string();
    }
    if path.is_empty() {
        return root;
    }
    if root.ends_with('/') {
        return format!("{root}{path}");
    }
    format!("{root}/{path}")
}

/// 输入路径的根：UNC 共享、`/` 或盘符（带斜杠）。
pub fn picker_root(input: &str) -> String {
    let value = normalize_picker_drive(input);
    if value.starts_with("//") {
        let mut segments = value[2..].split('/');
        let server = segments.next().unwrap_or("");
        let share = segments.next().unwrap_or("");
        if !server.is_empty() && !share.is_empty() {
            return format!("//{server}/{share}");
        }
        return "//".to_string();
    }
    if value.starts_with('/') {
        return "/".to_string();
    }
    let chars: Vec<char> = value.chars().collect();
    if chars.len() >= 3 && chars[0].is_ascii_alphabetic() && chars[1] == ':' && chars[2] == '/' {
        return value[..3].to_string();
    }
    String::new()
}

/// 上一级目录。
pub fn picker_parent(input: &str) -> String {
    let value = trim_picker_path(input);
    let root = picker_root(&value);

    if value == root {
        return value;
    }
    if value == "/" || value == "//" || is_drive_root(&value) {
        return value;
    }
    let Some(index) = value.rfind('/') else {
        return "/".to_string();
    };
    if index < root.chars().count() {
        return root;
    }
    if index == 0 {
        return "/".to_string();
    }
    if index == 2
        && value
            .chars()
            .next()
            .is_some_and(|ch| ch.is_ascii_alphabetic())
    {
        return value[..3].to_string();
    }
    value[..index].to_string()
}

/// 展示用路径：Windows 盘符转反斜杠，Unix 用 `~` 替换 home 前缀。
pub fn display_picker_path(path: &str, home: &str) -> String {
    let value = trim_picker_path(path);
    let home_trimmed = trim_picker_path(home);
    if is_windows_root(&home_trimmed) || is_windows_root(&value) {
        return value.replace('/', "\\");
    }
    let tilde = picker_tilde(&value, home);
    if tilde.is_empty() { value } else { tilde }
}

fn picker_tilde(path: &str, home: &str) -> String {
    if home.is_empty() {
        return String::new();
    }
    let root = trim_picker_path(home);
    if is_windows_root(&root) {
        return String::new();
    }
    if path == root {
        return "~".to_string();
    }
    match path.strip_prefix(&format!("{root}/")) {
        Some(rest) => format!("~/{rest}"),
        None => String::new(),
    }
}

/// 最近路径列表里缩略显示。
pub fn shorten_picker_recent_path(path: &str, home: &str) -> String {
    let display = display_picker_path(path, home);
    if let Some(rest) = display.strip_prefix("~/") {
        let parts: Vec<&str> = rest.split('/').filter(|part| !part.is_empty()).collect();
        if parts.len() <= 2 {
            return display;
        }
        return format!("~/…/{}", parts[parts.len() - 2..].join("/"));
    }
    if display.starts_with('/') && !display.starts_with("//") {
        let parts: Vec<&str> = display[1..]
            .split('/')
            .filter(|part| !part.is_empty())
            .collect();
        if parts.len() <= 2 {
            return display;
        }
        return format!("/{}/…/{}", parts[0], parts[parts.len() - 2..].join("/"));
    }
    if is_windows_root(&display) {
        let parts: Vec<&str> = display
            .split('\\')
            .filter(|part| !part.is_empty())
            .collect();
        if parts.len() <= 3 {
            return display;
        }
        return format!(
            "{}\\…\\{}",
            parts[0],
            parts[parts.len() - 2..].join("\\")
        );
    }
    display
}

/// 取原生路径：Windows 路径统一反斜杠。
pub fn native_picker_path(path: &str) -> String {
    let value = trim_picker_path(path);
    if is_windows_root(&value) || value.starts_with("//") {
        value.replace('/', "\\")
    } else {
        value
    }
}

/// 通过文件名在候选路径里找不区分大小写的精确匹配。
pub fn picker_exact_filename_match<'a>(paths: &'a [String], tail: &str) -> Option<&'a str> {
    let lower = tail.to_lowercase();
    paths
        .iter()
        .find(|path| get_filename(path).to_lowercase() == lower)
        .map(String::as_str)
}

fn is_windows_root(value: &str) -> bool {
    let chars: Vec<char> = value.chars().collect();
    chars.len() >= 2 && chars[0].is_ascii_alphabetic() && chars[1] == ':'
}

fn expand_tilde(input: &str, home: &str) -> String {
    expand_tilde_with(input, &normalize_picker_path(home))
}

fn expand_tilde_with(input: &str, home: &str) -> String {
    if input == "~" {
        return home.to_string();
    }
    match input.strip_prefix("~/") {
        Some(rest) => format!("{home}/{rest}"),
        None => input.to_string(),
    }
}

// ---------------------------------------------------------------------------
// 创建 worktree 的校验
// ---------------------------------------------------------------------------

/// 创建 worktree 的输入。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CreateWorktreeInput {
    pub directory: String,
    pub project_id: Option<String>,
    pub project_canonical: Option<String>,
    pub branch: Option<String>,
}

/// 校验通过后提交给服务器的参数。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CreateWorktreeRequest {
    pub directory: String,
    pub project_id: String,
    pub from: String,
    pub branch: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CreateWorkspaceError {
    MissingDirectory,
    MissingProject,
    MissingCanonical,
    InvalidBranch(String),
}

impl std::fmt::Display for CreateWorkspaceError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::MissingDirectory => write!(formatter, "没有指定工作区目录"),
            Self::MissingProject => write!(formatter, "没有选择项目"),
            Self::MissingCanonical => write!(formatter, "项目缺少主仓库目录"),
            Self::InvalidBranch(reason) => write!(formatter, "分支名不合法：{reason}"),
        }
    }
}

impl std::error::Error for CreateWorkspaceError {}

/// 校验并生成创建 worktree 的请求参数。
pub fn prepare_create_worktree(
    input: &CreateWorktreeInput,
) -> Result<CreateWorktreeRequest, CreateWorkspaceError> {
    let directory = input.directory.trim();
    if directory.is_empty() {
        return Err(CreateWorkspaceError::MissingDirectory);
    }
    let project_id = input
        .project_id
        .as_deref()
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .ok_or(CreateWorkspaceError::MissingProject)?;
    let from = input
        .project_canonical
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or(CreateWorkspaceError::MissingCanonical)?;
    let branch = match input
        .branch
        .as_deref()
        .map(str::trim)
        .filter(|branch| !branch.is_empty())
    {
        Some(branch) => Some(validate_branch_name(branch)?),
        None => None,
    };

    Ok(CreateWorktreeRequest {
        directory: directory.to_string(),
        project_id: project_id.to_string(),
        from: from.to_string(),
        branch,
    })
}

/// 按 git ref 规则检查分支名；返回原分支名或具体原因。
pub fn validate_branch_name(branch: &str) -> Result<String, CreateWorkspaceError> {
    if branch.is_empty() {
        return Err(CreateWorkspaceError::InvalidBranch("分支名不能为空".into()));
    }
    if branch.starts_with('-') {
        return Err(CreateWorkspaceError::InvalidBranch(
            "分支名不能以短横线开头".into(),
        ));
    }
    if branch.starts_with('/') || branch.ends_with('/') || branch.ends_with('.') {
        return Err(CreateWorkspaceError::InvalidBranch(
            "分支名不能以斜杠或点结尾".into(),
        ));
    }
    if branch.contains("..") || branch.contains("//") || branch.contains("@{") {
        return Err(CreateWorkspaceError::InvalidBranch(
            "分支名不能包含 ..、// 或 @{".into(),
        ));
    }
    if branch
        .chars()
        .any(|ch| ch.is_control() || ch.is_whitespace() || "~^:?*[\\".contains(ch))
    {
        return Err(CreateWorkspaceError::InvalidBranch(
            "分支名包含不允许的字符".into(),
        ));
    }
    for component in branch.split('/') {
        if component.starts_with('.') || component.ends_with(".lock") {
            return Err(CreateWorkspaceError::InvalidBranch(
                "分支名的路径段不能以点开头或以 .lock 结尾".into(),
            ));
        }
    }
    Ok(branch.to_string())
}

/// 创建前检查目标目录是否与项目主仓库或已登记工作区冲突。
pub fn workspace_directory_conflict(
    project: Option<&super::paths::WorkspaceProject>,
    directory: &str,
) -> Option<&'static str> {
    let project = project?;
    if super::paths::same_directory(&project.worktree, directory) {
        return Some("目标目录就是项目主仓库");
    }
    if super::paths::is_workspace_directory(Some(project), directory) {
        return Some("该目录已经是已登记的工作区");
    }
    None
}
