// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 知识库域模型：库、文档、导入任务、预览与检索状态机，以及展示格式化。
//! 对应 Electron `packages/app/src/knowledge/{store,import-status,preview-machine,display}.ts`
//! 与 `workspace/{format,search-machine}.ts`。

use std::collections::BTreeMap;

/// 文档在知识库中的类型分组（对应 `KnowledgeFileKind`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KnowledgeFileKind {
    Document,
    Spreadsheet,
    Text,
}

/// 文档处理生命周期（对应 `KnowledgeFileStatus`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KnowledgeFileStatus {
    Pending,
    Parsing,
    Indexing,
    Ready,
    Failed,
}

impl KnowledgeFileStatus {
    pub fn label(self) -> &'static str {
        match self {
            Self::Pending => "排队中",
            Self::Parsing => "解析中",
            Self::Indexing => "索引中",
            Self::Ready => "已就绪",
            Self::Failed => "处理失败",
        }
    }

    pub fn is_busy(self) -> bool {
        matches!(self, Self::Pending | Self::Parsing | Self::Indexing)
    }
}

/// 文档处理状态；缺省处理信息的历史文档视为可读。
#[derive(Clone, Debug, PartialEq)]
pub struct KnowledgeFileProcessing {
    pub status: KnowledgeFileStatus,
    /// 0-100，解析或索引过程中使用。
    pub progress: Option<f32>,
    /// 索引为这份文档保留的切片数。
    pub chunks: Option<u32>,
    /// 已经带有向量的切片数。
    pub embedded: Option<u32>,
    pub error: Option<String>,
    pub at: Option<i64>,
}

/// 一次导入的统计（对应 `KnowledgeImportStats`）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KnowledgeImportStats {
    pub scanned: u32,
    pub kept: u32,
    pub duplicates: u32,
    pub similar: u32,
    pub skipped: u32,
}

/// 知识库中的一份资料（对应 `KnowledgeFile`）。
#[derive(Clone, Debug, PartialEq)]
pub struct KnowledgeFile {
    pub path: String,
    pub name: String,
    /// 库内显示名；磁盘原文件保留自己的名字。
    pub label: Option<String>,
    pub size: u64,
    pub kind: KnowledgeFileKind,
    pub root: String,
    /// 原始文档的绝对路径。
    pub source: String,
    pub hash: String,
    pub signature: String,
    pub length: u64,
    /// 库内归档文件夹；缺省表示跟随导入根目录。
    pub folder: Option<String>,
    pub favorite: bool,
    pub opened_at: Option<i64>,
    pub updated_at: Option<i64>,
    /// 移入回收站的时间；保留记录以便恢复。
    pub deleted_at: Option<i64>,
    /// 导入判定离题的原因，或手工作品的标记说明。
    pub flag: Option<String>,
    pub processing: Option<KnowledgeFileProcessing>,
}

/// 服务端索引健康状态（对应 `KnowledgeInfo["status"]`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LibraryStatus {
    Empty,
    Indexing,
    Ready,
    Failed,
}

impl LibraryStatus {
    pub fn label(self) -> &'static str {
        match self {
            Self::Empty => "未索引",
            Self::Indexing => "索引中",
            Self::Ready => "已就绪",
            Self::Failed => "索引失败",
        }
    }
}

/// 知识库当前的索引统计。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KnowledgeIndexHealth {
    pub status: LibraryStatus,
    pub embedded: u32,
    pub chunks: u32,
}

/// 导入判定可能不相关的文档。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KnowledgeFlag {
    pub path: String,
    pub reason: String,
}

/// 被导入跳过的原因（对应 `KnowledgeDiscardReason`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiscardReason {
    Duplicate,
    Similar,
    OffTopic,
    Unsupported,
    Empty,
    Unreadable,
}

/// 被跳过条目的分组：重复与相似逐条解释，其余共用一个列表。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiscardGroup {
    Duplicate,
    Similar,
    Ignored,
}

impl DiscardGroup {
    pub fn label(self) -> &'static str {
        match self {
            Self::Duplicate => "已去重",
            Self::Similar => "相似跳过",
            Self::Ignored => "已忽略",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KnowledgeDiscard {
    pub path: String,
    pub name: String,
    pub reason: DiscardReason,
    pub detail: Option<String>,
}

/// 一个知识库（对应 `KnowledgeLibrary`）。
#[derive(Clone, Debug, PartialEq)]
pub struct KnowledgeLibrary {
    pub id: String,
    pub name: String,
    /// 建库时写的用途说明；导入据此判断离题文档。
    pub description: Option<String>,
    pub created_at: i64,
    pub files: Vec<KnowledgeFile>,
    pub sources: Vec<String>,
    pub stats: KnowledgeImportStats,
    pub discards: Vec<KnowledgeDiscard>,
    pub flags: Vec<KnowledgeFlag>,
    pub favorite: bool,
    pub opened_at: Option<i64>,
    pub updated_at: Option<i64>,
    pub folders: Vec<String>,
    pub index: KnowledgeIndexHealth,
}

/// 导入阶段（对应 `KnowledgeImportProgress["stage"]` 加上上传阶段）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImportStage {
    Scan,
    Parse,
    Convert,
    Chunk,
    Embed,
    Upload,
    Done,
}

impl ImportStage {
    pub fn label(self) -> &'static str {
        match self {
            Self::Scan => "扫描文件",
            Self::Parse => "解析文档",
            Self::Convert => "转换格式",
            Self::Chunk => "切分片段",
            Self::Embed => "建立向量",
            Self::Upload => "同步到服务端",
            Self::Done => "完成",
        }
    }
}

/// 工作区正在跟进的单次导入。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportJob {
    pub library_id: String,
    pub stage: ImportStage,
    pub current: String,
    pub processed: u32,
    pub total: u32,
    pub kept: u32,
    pub duplicates: u32,
    pub similar: u32,
    pub skipped: u32,
}

impl ImportJob {
    pub fn new(library_id: &str) -> Self {
        Self {
            library_id: library_id.to_string(),
            stage: ImportStage::Scan,
            current: String::new(),
            processed: 0,
            total: 0,
            kept: 0,
            duplicates: 0,
            similar: 0,
            skipped: 0,
        }
    }
}

/// 导入进度存放在路由之外：用户离开知识库后桌面进程仍在导入，回来必须能看到进度。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ImportJobs {
    jobs: BTreeMap<String, ImportJob>,
}

impl ImportJobs {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get(&self, library_id: &str) -> Option<&ImportJob> {
        self.jobs.get(library_id)
    }

    pub fn begin(&mut self, library_id: &str) -> &mut ImportJob {
        self.jobs
            .entry(library_id.to_string())
            .or_insert_with(|| ImportJob::new(library_id))
    }

    /// 迟到的事件不能为已经结束的运行重新拉起横幅，因此只更新已存在的任务。
    pub fn update(&mut self, progress: ImportJob) -> bool {
        let Some(job) = self.jobs.get_mut(&progress.library_id) else {
            return false;
        };
        *job = progress;
        true
    }

    /// 工作区重新打开时接管桌面进程仍在进行的导入。
    pub fn resume(&mut self, progress: ImportJob) {
        self.jobs.insert(progress.library_id.clone(), progress);
    }

    pub fn set_stage(&mut self, library_id: &str, stage: ImportStage) -> bool {
        let Some(job) = self.jobs.get_mut(library_id) else {
            return false;
        };
        job.stage = stage;
        true
    }

    /// 文档已经读完，横幅改为跟进把文档交给服务端的请求。
    pub fn upload(&mut self, library_id: &str, read: u32, total: u32, current: &str) -> bool {
        let Some(job) = self.jobs.get_mut(library_id) else {
            return false;
        };
        job.stage = ImportStage::Upload;
        job.processed = read;
        job.total = total;
        job.current = current.to_string();
        true
    }

    pub fn end(&mut self, library_id: &str) -> bool {
        self.jobs.remove(library_id).is_some()
    }
}

/// 文件预览生命周期；路径放在每个阶段里，迟到的读取不会显示到另一份文件上。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PreviewState {
    Idle,
    Loading {
        path: String,
    },
    Ready {
        path: String,
        text: String,
    },
    /// 读取失败保留路径，便于对同一份文件重试。
    Failed {
        path: String,
        message: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PreviewEvent {
    FileOpened { path: String },
    FileLoaded { path: String, text: String },
    FileFailed { path: String, message: String },
    FileClosed,
}

impl PreviewState {
    pub fn path(&self) -> &str {
        match self {
            Self::Idle => "",
            Self::Loading { path } | Self::Ready { path, .. } | Self::Failed { path, .. } => path,
        }
    }
}

/// 预览状态机（对应 `preview-machine.ts`）。
pub fn preview_transition(state: PreviewState, event: PreviewEvent) -> PreviewState {
    match event {
        PreviewEvent::FileOpened { path } => {
            if let PreviewState::Loading { path: current } = &state
                && *current == path
            {
                return state;
            }
            PreviewState::Loading { path }
        }
        PreviewEvent::FileLoaded { path, text } => match state {
            PreviewState::Loading { path: current } if current == path => {
                PreviewState::Ready { path, text }
            }
            _ => state,
        },
        PreviewEvent::FileFailed { path, message } => match &state {
            PreviewState::Idle => state,
            current if current.path() != path => state,
            _ => PreviewState::Failed { path, message },
        },
        PreviewEvent::FileClosed => match state {
            PreviewState::Idle => state,
            _ => PreviewState::Idle,
        },
    }
}

/// 一条检索命中。字段与 `workspace/data.ts` 的 `SearchHit` 对齐，供检索视图渲染。
#[derive(Clone, Debug, PartialEq)]
pub struct SearchHit {
    pub library_id: String,
    pub library_name: String,
    pub path: String,
    pub title: String,
    pub snippet: String,
    pub score: f32,
    pub ordinal: Option<u32>,
}

/// 检索四个可观察阶段；每个结果携带它回答的 attempt，过期结果不能覆盖当前结果。
#[derive(Clone, Debug, PartialEq)]
pub enum SearchState {
    Idle,
    Searching {
        query: String,
        attempt: u64,
    },
    Ready {
        query: String,
        attempt: u64,
        hits: Vec<SearchHit>,
        elapsed: u64,
    },
    Failed {
        query: String,
        attempt: u64,
        message: String,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub enum SearchEvent {
    QuerySubmitted {
        query: String,
        attempt: u64,
    },
    QueryCompleted {
        attempt: u64,
        hits: Vec<SearchHit>,
        elapsed: u64,
    },
    QueryFailed {
        attempt: u64,
        message: String,
    },
    QueryCleared,
}

/// 检索状态机（对应 `search-machine.ts`）。
pub fn search_transition(state: SearchState, event: SearchEvent) -> SearchState {
    match event {
        SearchEvent::QueryCleared => SearchState::Idle,
        SearchEvent::QuerySubmitted { query, attempt } => SearchState::Searching { query, attempt },
        SearchEvent::QueryCompleted {
            attempt,
            hits,
            elapsed,
        } => match state {
            SearchState::Searching {
                query,
                attempt: current,
            } if current == attempt => SearchState::Ready {
                query,
                attempt: current,
                hits,
                elapsed,
            },
            other => other,
        },
        SearchEvent::QueryFailed { attempt, message } => match state {
            SearchState::Searching {
                query,
                attempt: current,
            } if current == attempt => SearchState::Failed {
                query,
                attempt: current,
                message,
            },
            other => other,
        },
    }
}

/// 正在展示的命中；检索尚未完成时为空。
pub fn visible_hits(state: &SearchState) -> &[SearchHit] {
    match state {
        SearchState::Ready { hits, .. } => hits,
        _ => &[],
    }
}

/// 重复与近似重复逐条解释，其余原因合并到忽略列表。
pub fn discard_group(reason: DiscardReason) -> DiscardGroup {
    match reason {
        DiscardReason::Duplicate => DiscardGroup::Duplicate,
        DiscardReason::Similar => DiscardGroup::Similar,
        _ => DiscardGroup::Ignored,
    }
}

/// 被转换的文档以 Markdown 存储，因此库内名称与原文件名不同。
pub fn is_converted(file: &KnowledgeFile) -> bool {
    file.name.to_lowercase().ends_with(".md") && !file.source.to_lowercase().ends_with(".md")
}

/// 导入根目录的最后一段：根目录本身已经代表知识库名称。
pub fn group_label(directory: &str) -> String {
    directory
        .split(['/', '\\'])
        .filter(|part| !part.is_empty())
        .next_back()
        .map(str::to_string)
        .unwrap_or_else(|| directory.to_string())
}

/// 展示用的格式分组（对应 `format.ts` 的 `FileTypeGroup`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileTypeGroup {
    Markdown,
    Pdf,
    Office,
    Html,
    Other,
}

impl FileTypeGroup {
    pub fn label(self) -> &'static str {
        match self {
            Self::Markdown => "Markdown",
            Self::Pdf => "PDF",
            Self::Office => "Office",
            Self::Html => "HTML",
            Self::Other => "其他",
        }
    }
}

pub fn file_type(file: &KnowledgeFile) -> FileTypeGroup {
    let source = if file.source.is_empty() {
        &file.name
    } else {
        &file.source
    };
    let lower = source.to_lowercase();
    let ext = match lower.rfind('.') {
        Some(index) => &lower[index + 1..],
        None => lower.as_str(),
    };
    match ext {
        "md" | "markdown" | "txt" => FileTypeGroup::Markdown,
        "pdf" => FileTypeGroup::Pdf,
        "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" => FileTypeGroup::Office,
        "html" | "htm" => FileTypeGroup::Html,
        _ => FileTypeGroup::Other,
    }
}

/// 没有处理信息的历史文档视为已就绪。
pub fn file_status(file: &KnowledgeFile) -> KnowledgeFileStatus {
    file.processing
        .as_ref()
        .map(|processing| processing.status)
        .unwrap_or(KnowledgeFileStatus::Ready)
}

pub fn file_chunks(file: &KnowledgeFile) -> u32 {
    file.processing
        .as_ref()
        .and_then(|processing| processing.chunks)
        .unwrap_or(0)
}

pub fn file_vectors(file: &KnowledgeFile) -> u32 {
    file.processing
        .as_ref()
        .and_then(|processing| processing.embedded)
        .unwrap_or(0)
}

/// 列表显示的名字：用户重命名过就用库内标签，否则用文件名。
pub fn full_name(file: &KnowledgeFile) -> &str {
    file.label.as_deref().unwrap_or(&file.name)
}

pub fn file_name(file: &KnowledgeFile) -> &str {
    let name = full_name(file);
    match name.rfind('.') {
        Some(index) if index > 0 => &name[..index],
        _ => name,
    }
}

/// 文档归档的文件夹；导入时默认使用根目录路径。
pub fn file_folder(file: &KnowledgeFile) -> String {
    if let Some(folder) = &file.folder
        && !folder.is_empty()
    {
        return folder.clone();
    }
    match file.path.rfind('/') {
        Some(index) if index > 0 => file.path[..index].to_string(),
        _ => String::new(),
    }
}

pub fn format_bytes(size: f64) -> String {
    if !size.is_finite() || size <= 0.0 {
        return "—".to_string();
    }
    if size < 1024.0 {
        return format!("{} B", size as i64);
    }
    if size < 1024.0 * 1024.0 {
        let kb = ((size / 1024.0).round() as i64).max(1);
        return format!("{kb} KB");
    }
    format!("{:.1} MB", size / (1024.0 * 1024.0))
}

/// 近期时间保持相对描述，超过一周显示日期。
pub fn format_when(at: Option<i64>, now: i64) -> String {
    let Some(at) = at.filter(|value| *value > 0) else {
        return "从未".to_string();
    };
    let delta = now - at;
    if delta < 60_000 {
        return "刚刚".to_string();
    }
    if delta < 3_600_000 {
        return format!("{} 分钟前", delta / 60_000);
    }
    if delta < 86_400_000 {
        return format!("{} 小时前", delta / 3_600_000);
    }
    if delta < 7 * 86_400_000 {
        return format!("{} 天前", delta / 86_400_000);
    }
    let days = at.div_euclid(86_400_000);
    let (_, month, day) = civil_from_days(days);
    format!("{month}月{day}日")
}

/// 由 Unix 天数换算公历日期（Howard Hinnant 的 civil_from_days 算法）。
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

/// 知识库自身时间戳缺省时退回创建时间，避免行内留白。
pub fn library_updated_at(library: &KnowledgeLibrary) -> i64 {
    library.updated_at.unwrap_or(library.created_at)
}

pub fn file_updated_at(file: &KnowledgeFile) -> i64 {
    file.updated_at.or(file.opened_at).unwrap_or(0)
}

/// 工作区给导入来源起的短名称。
pub fn source_label(root: &str) -> String {
    let trimmed = root.trim_end_matches(['/', '\\']);
    trimmed
        .split(['/', '\\'])
        .filter(|part| !part.is_empty())
        .next_back()
        .map(str::to_string)
        .unwrap_or_else(|| root.to_string())
}

/// 服务端后台索引：库报告 `indexing` 而仍有切片未嵌入时，文档显示索引中。
pub fn processing_of(
    status: LibraryStatus,
    chunk_count: Option<u32>,
    embedded_chunk_count: Option<u32>,
) -> KnowledgeFileProcessing {
    let chunks = chunk_count.unwrap_or(0);
    let embedded = embedded_chunk_count.unwrap_or(0);
    let status = match status {
        LibraryStatus::Failed => KnowledgeFileStatus::Failed,
        LibraryStatus::Indexing if embedded < chunks => KnowledgeFileStatus::Indexing,
        _ => KnowledgeFileStatus::Ready,
    };
    KnowledgeFileProcessing {
        status,
        progress: None,
        chunks: Some(chunks),
        embedded: Some(embedded),
        error: None,
        at: None,
    }
}
