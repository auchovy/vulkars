// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 知识库工作区的导航与选择状态，以及书架 / 书本 / 检索三面用的纯筛选与排序。
//! 对应 Electron `packages/app/src/knowledge/workspace/{state,shelf,book}.tsx`。

use super::model::{
    KnowledgeFile, KnowledgeLibrary, file_folder, file_name, file_status, file_updated_at,
    format_when, full_name, library_updated_at,
};

/// 内容页每页条目数。
pub const PAGE_SIZE: usize = 20;

/// 知识库目的地的三个面：书架、打开的一本书、全文检索。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkspaceView {
    Libraries,
    Library,
    Search,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LibrarySort {
    Updated,
    Name,
    Count,
}

impl LibrarySort {
    pub fn label(self) -> &'static str {
        match self {
            Self::Updated => "最近更新",
            Self::Name => "名称",
            Self::Count => "文档数",
        }
    }

    /// 单按钮排序入口：每次点击切到下一个排序方式。
    pub fn next(self) -> Self {
        match self {
            Self::Updated => Self::Name,
            Self::Name => Self::Count,
            Self::Count => Self::Updated,
        }
    }
}

/// 目录页一次只按一种处理状态收窄章节列表。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatusFilter {
    All,
    Ready,
    Busy,
    Flag,
}

impl StatusFilter {
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "全部状态",
            Self::Ready => "已就绪",
            Self::Busy => "处理中",
            Self::Flag => "失败",
        }
    }
}

/// 章节状态到筛选分组的映射：失败归标记，就绪归就绪，其余都在处理中。
pub fn file_state(status: super::model::KnowledgeFileStatus) -> StatusFilter {
    use super::model::KnowledgeFileStatus::{Failed, Ready};
    match status {
        Failed => StatusFilter::Flag,
        Ready => StatusFilter::Ready,
        _ => StatusFilter::Busy,
    }
}

/// 工作区自己的导航与选择；库内容仍留在知识库存储里。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkspaceState {
    pub view: WorkspaceView,
    pub library_id: Option<String>,
    pub doc_path: Option<String>,
    /// 目录页在本书内查找的查询词。
    pub query: String,
    pub status: StatusFilter,
    /// 章节必须来自的导入来源；缺省表示全部文件夹。
    pub folder: Option<String>,
    /// 目录页页码，从 1 开始，由书本按筛选后的长度夹紧。
    pub file_page: usize,
    /// 书架的标题筛选。
    pub library_query: String,
    pub library_sort: LibrarySort,
    pub search_query: String,
    /// 快捷键重新打开检索视图时递增，用于重新聚焦输入框。
    pub search_focused: u64,
}

impl Default for WorkspaceState {
    fn default() -> Self {
        Self {
            view: WorkspaceView::Libraries,
            library_id: None,
            doc_path: None,
            query: String::new(),
            status: StatusFilter::All,
            folder: None,
            file_page: 1,
            library_query: String::new(),
            library_sort: LibrarySort::Updated,
            search_query: String::new(),
            search_focused: 0,
        }
    }
}

impl WorkspaceState {
    pub fn go(&mut self, view: WorkspaceView) {
        self.view = view;
    }

    pub fn open_library(&mut self, library_id: &str) {
        self.library_id = Some(library_id.to_string());
        self.view = WorkspaceView::Library;
        self.query.clear();
        self.status = StatusFilter::All;
        self.folder = None;
        self.file_page = 1;
        self.doc_path = None;
    }

    pub fn close_library(&mut self) {
        self.library_id = None;
        self.doc_path = None;
        self.view = WorkspaceView::Libraries;
    }

    /// 打开书本右页的章节。
    pub fn open_doc(&mut self, library_id: &str, path: &str) {
        self.library_id = Some(library_id.to_string());
        self.doc_path = Some(path.to_string());
    }

    pub fn close_doc(&mut self) {
        self.doc_path = None;
    }

    pub fn clear_file_filters(&mut self) {
        self.query.clear();
        self.status = StatusFilter::All;
        self.folder = None;
        self.file_page = 1;
    }

    pub fn open_search(&mut self) {
        self.view = WorkspaceView::Search;
        self.search_focused += 1;
    }
}

/// 未删除的可读文档，按更新时间从新到旧排列。
pub fn own_files(library: &KnowledgeLibrary) -> Vec<KnowledgeFile> {
    let mut files: Vec<KnowledgeFile> = library
        .files
        .iter()
        .filter(|file| file.deleted_at.is_none())
        .cloned()
        .collect();
    files.sort_by_key(|file| std::cmp::Reverse(file_updated_at(file)));
    files
}

/// 章节列表按状态、文件夹与查询词过滤。
pub fn filter_files(
    files: &[KnowledgeFile],
    query: &str,
    status: StatusFilter,
    folder: Option<&str>,
) -> Vec<KnowledgeFile> {
    let needle = query.trim().to_lowercase();
    files
        .iter()
        .filter(|file| status == StatusFilter::All || file_state(file_status(file)) == status)
        .filter(|file| folder.is_none_or(|target| file_folder(file) == target))
        .filter(|file| {
            if needle.is_empty() {
                return true;
            }
            let haystack = format!("{}\n{}", file_name(file), file.path).to_lowercase();
            haystack.contains(&needle)
        })
        .cloned()
        .collect()
}

/// 筛选后的章节分页；页码按筛选后的长度夹紧。
pub fn paged_files(files: &[KnowledgeFile], page: usize) -> (usize, Vec<KnowledgeFile>) {
    let page_count = files.len().div_ceil(PAGE_SIZE).max(1);
    let page = page.clamp(1, page_count);
    let start = (page - 1) * PAGE_SIZE;
    let end = (start + PAGE_SIZE).min(files.len());
    (page, files[start..end].to_vec())
}

/// 各状态分组下的章节数。
pub fn file_counts(files: &[KnowledgeFile]) -> (usize, usize, usize, usize) {
    let mut ready = 0;
    let mut busy = 0;
    let mut flag = 0;
    for file in files {
        match file_state(file_status(file)) {
            StatusFilter::Ready => ready += 1,
            StatusFilter::Busy => busy += 1,
            StatusFilter::Flag => flag += 1,
            StatusFilter::All => {}
        }
    }
    (files.len(), ready, busy, flag)
}

/// 书架上显示的知识库：按查询词筛名称与说明，再按选定顺序排列。
pub fn shelf_rows(
    libraries: &[KnowledgeLibrary],
    query: &str,
    sort: LibrarySort,
) -> Vec<KnowledgeLibrary> {
    let needle = query.trim().to_lowercase();
    let mut rows: Vec<KnowledgeLibrary> = libraries
        .iter()
        .filter(|library| {
            if needle.is_empty() {
                return true;
            }
            let haystack = format!(
                "{}\n{}",
                library.name,
                library.description.as_deref().unwrap_or("")
            )
            .to_lowercase();
            haystack.contains(&needle)
        })
        .cloned()
        .collect();

    match sort {
        LibrarySort::Name => rows.sort_by(|left, right| left.name.cmp(&right.name)),
        LibrarySort::Count => rows.sort_by(|left, right| {
            own_files(right)
                .len()
                .cmp(&own_files(left).len())
                .then_with(|| left.name.cmp(&right.name))
        }),
        LibrarySort::Updated => {
            rows.sort_by_key(|library| std::cmp::Reverse(library_updated_at(library)));
        }
    }
    rows
}

/// 书架顶部汇总：知识库数、文档数、段落数与向量数。
pub fn shelf_totals(libraries: &[KnowledgeLibrary]) -> (usize, usize, usize, usize) {
    let mut documents = 0;
    let mut chunks = 0;
    let mut vectors = 0;
    for library in libraries {
        let files = own_files(library);
        documents += files.len();
        chunks += files
            .iter()
            .map(|file| super::model::file_chunks(file) as usize)
            .sum::<usize>();
        vectors += library.index.embedded as usize;
    }
    (libraries.len(), documents, chunks, vectors)
}

/// 书本左侧目录按文件夹分组，保留筛选后的顺序。
pub fn file_groups(files: &[KnowledgeFile]) -> Vec<(String, Vec<KnowledgeFile>)> {
    let mut groups: Vec<(String, Vec<KnowledgeFile>)> = Vec::new();
    for file in files {
        let directory = match file.path.rfind('/') {
            Some(index) if index > 0 => file.path[..index].to_string(),
            _ => String::new(),
        };
        if let Some((_, entries)) = groups.iter_mut().find(|(name, _)| *name == directory) {
            entries.push(file.clone());
        } else {
            groups.push((directory, vec![file.clone()]));
        }
    }
    groups
}

/// 知识库列表行需要的摘要文案。
pub fn library_meta(library: &KnowledgeLibrary, now: i64) -> String {
    let files = own_files(library);
    let processing = files
        .iter()
        .filter(|file| file_status(file).is_busy())
        .count();
    let failed = files
        .iter()
        .filter(|file| file_status(file) == super::model::KnowledgeFileStatus::Failed)
        .count();
    let mut parts = vec![format!("{} 份资料", files.len())];
    if processing > 0 {
        parts.push(format!("{processing} 个处理中"));
    }
    if failed > 0 {
        parts.push(format!("{failed} 个失败"));
    }
    parts.push(format!(
        "更新于 {}",
        format_when(Some(library_updated_at(library)), now)
    ));
    parts.join(" · ")
}

/// 行内展示的文件标题：重命名后的标签优先。
pub fn file_display_title(file: &KnowledgeFile) -> String {
    full_name(file).to_string()
}
