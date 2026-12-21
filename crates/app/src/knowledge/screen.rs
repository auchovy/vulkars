// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 知识库屏幕：书架、打开的书本（目录 + 阅读页）与全文检索三个面。
//! 对外契约与 Electron `packages/app/src/knowledge/route.tsx` 的工作区一致。
//!
//! 视觉与布局由 [`ui::knowledge`] 提供；这里只维护工作区状态、驱动预览与检索
//! 状态机，并把模型投影成借用视图后回传动作。

use gpui::{App, Context, Div, Entity, Render, Subscription, Window, prelude::*};

use ui::knowledge::book::{
    BookView, ChapterListView, ChapterRowView, ImportBannerView, OpenBookView, PagerView,
    StatusTab, TocView,
};
use ui::knowledge::reader::{ChapterReaderView, ReaderContentView, ReaderView};
use ui::knowledge::{BodyView, HeaderView, KnowledgeAction, KnowledgeView};
use ui::knowledge::search::{SearchHitView, SearchReadyView, SearchView};
use ui::knowledge::shelf::{LibraryCardView, ShelfSort, ShelfView};
use ui::theme::Theme;

use crate::navigation::Navigation;

use super::model::{
    ImportJobs, KnowledgeFileStatus, KnowledgeLibrary, PreviewEvent, PreviewState, SearchEvent,
    SearchHit, SearchState, file_chunks, file_folder, file_name, file_status, file_type,
    file_vectors, format_bytes, format_when, group_label, preview_transition, search_transition,
    source_label, visible_hits,
};
use super::workspace::{
    LibrarySort, StatusFilter, WorkspaceState, WorkspaceView, file_counts, filter_files,
    own_files, paged_files, shelf_rows, shelf_totals,
};

/// 知识库屏幕实体。主 agent 在路由分发处用 [`Screen::new`] 创建并按需渲染。
pub struct Screen {
    _navigation_sub: Subscription,
    pub state: WorkspaceState,
    pub libraries: Vec<KnowledgeLibrary>,
    pub preview: PreviewState,
    pub search: SearchState,
    pub imports: ImportJobs,
    pub search_attempt: u64,
    pub loaded: bool,
}

impl Screen {
    pub fn new(cx: &mut Context<Self>, navigation: Entity<Navigation>) -> Self {
        let subscription = cx.observe(&navigation, |_, _, cx| cx.notify());
        Self {
            _navigation_sub: subscription,
            state: WorkspaceState::default(),
            libraries: Vec::new(),
            preview: PreviewState::Idle,
            search: SearchState::Idle,
            imports: ImportJobs::new(),
            search_attempt: 0,
            loaded: false,
        }
    }

    /// 服务端列表返回后替换本地库视图。
    pub fn set_libraries(&mut self, libraries: Vec<KnowledgeLibrary>, cx: &mut Context<Self>) {
        self.libraries = libraries;
        self.loaded = true;
        cx.notify();
    }

    /// 提交一次检索；attempt 递增，旧 attempt 的返回由状态机丢弃。
    pub fn submit_search(&mut self, query: String, cx: &mut Context<Self>) {
        self.search_attempt += 1;
        self.search = search_transition(
            self.search.clone(),
            SearchEvent::QuerySubmitted {
                query: query.clone(),
                attempt: self.search_attempt,
            },
        );
        self.state.search_query = query;
        cx.notify();
    }

    /// 检索结果回到屏幕；attempt 不匹配时状态机保持原状。
    pub fn complete_search(
        &mut self,
        attempt: u64,
        hits: Vec<SearchHit>,
        elapsed: u64,
        cx: &mut Context<Self>,
    ) {
        self.search = search_transition(
            self.search.clone(),
            SearchEvent::QueryCompleted {
                attempt,
                hits,
                elapsed,
            },
        );
        cx.notify();
    }

    /// 检索失败回到屏幕；attempt 不匹配时状态机保持原状。
    pub fn fail_search(&mut self, attempt: u64, message: impl Into<String>, cx: &mut Context<Self>) {
        self.search = search_transition(
            self.search.clone(),
            SearchEvent::QueryFailed {
                attempt,
                message: message.into(),
            },
        );
        cx.notify();
    }

    fn current_library(&self) -> Option<&KnowledgeLibrary> {
        let id = self.state.library_id.as_deref()?;
        self.libraries.iter().find(|library| library.id == id)
    }

    fn header_note(&self) -> String {
        match self.state.view {
            WorkspaceView::Libraries => format!("{} 个知识库", self.libraries.len()),
            WorkspaceView::Library => self
                .current_library()
                .map(|library| format!("{} 份资料", own_files(library).len()))
                .unwrap_or_default(),
            WorkspaceView::Search => match &self.search {
                SearchState::Ready { hits, elapsed, .. } => {
                    format!("{} 条结果 · {elapsed} 毫秒", hits.len())
                }
                SearchState::Searching { query, .. } => format!("正在搜索「{query}」…"),
                SearchState::Failed { .. } => "搜索失败".to_string(),
                SearchState::Idle => "搜索所有已建立索引的知识库".to_string(),
            },
        }
    }

    fn handle_action(&mut self, action: KnowledgeAction, cx: &mut Context<Self>) {
        match action {
            KnowledgeAction::Back => {
                self.preview = PreviewState::Idle;
                self.state.close_library();
                cx.notify();
            }
            KnowledgeAction::OpenSearch => {
                self.state.open_search();
                cx.notify();
            }
            KnowledgeAction::OpenLibrary(id) => {
                self.preview = PreviewState::Idle;
                self.state.open_library(&id);
                cx.notify();
            }
            KnowledgeAction::SelectSort(sort) => {
                self.state.library_sort = match sort {
                    ShelfSort::Updated => LibrarySort::Updated,
                    ShelfSort::Name => LibrarySort::Name,
                    ShelfSort::Count => LibrarySort::Count,
                };
                cx.notify();
            }
            KnowledgeAction::SelectStatus(status) => {
                self.state.status = match status {
                    StatusTab::All => StatusFilter::All,
                    StatusTab::Ready => StatusFilter::Ready,
                    StatusTab::Busy => StatusFilter::Busy,
                    StatusTab::Flag => StatusFilter::Flag,
                };
                self.state.file_page = 1;
                cx.notify();
            }
            KnowledgeAction::OpenChapter { library_id, path } => {
                self.state.open_doc(&library_id, &path);
                self.preview = preview_transition(
                    self.preview.clone(),
                    PreviewEvent::FileOpened { path },
                );
                cx.notify();
            }
            KnowledgeAction::OpenFile(path) => {
                self.preview = preview_transition(
                    self.preview.clone(),
                    PreviewEvent::FileOpened { path },
                );
                cx.notify();
            }
            KnowledgeAction::PrevPage => {
                self.state.file_page = self.state.file_page.saturating_sub(1).max(1);
                cx.notify();
            }
            KnowledgeAction::NextPage => {
                self.state.file_page += 1;
                cx.notify();
            }
            KnowledgeAction::SearchDemo => {
                self.submit_search("索引".to_string(), cx);
                let attempt = self.search_attempt;
                self.fail_search(
                    attempt,
                    "知识库检索尚未接入后端（缺少检索命令）",
                    cx,
                );
            }
        }
    }

    fn render_shelf(&self, theme: &Theme, header: HeaderView<'_>, cx: &mut Context<Self>) -> Div {
        let now = now_millis();
        let (lib_count, docs, chunks, vectors) = shelf_totals(&self.libraries);
        let rows = shelf_rows(
            &self.libraries,
            &self.state.library_query,
            self.state.library_sort,
        );
        let summary = format!(
            "{lib_count} 个知识库 · {docs} 份文档 · {chunks} 个段落 · {vectors} 条向量"
        );
        let sources: Vec<String> = rows
            .iter()
            .map(|library| {
                library
                    .sources
                    .first()
                    .map(|root| source_label(root))
                    .unwrap_or_else(|| "本地".to_string())
            })
            .collect();
        let metas: Vec<String> = rows
            .iter()
            .map(|library| {
                let files = own_files(library);
                let chunks: u32 = files.iter().map(file_chunks).sum();
                format!(
                    "{} 份文档 · {} 个段落 · 更新于 {}",
                    files.len(),
                    chunks,
                    format_when(library.updated_at.or(Some(library.created_at)), now)
                )
            })
            .collect();
        let cards: Vec<LibraryCardView<'_>> = rows
            .iter()
            .zip(&sources)
            .zip(&metas)
            .map(|((library, source), meta)| LibraryCardView {
                id: &library.id,
                name: &library.name,
                source,
                status: library.index.status.label(),
                description: library.description.as_deref(),
                meta,
            })
            .collect();
        let view = KnowledgeView {
            header,
            body: BodyView::Shelf(ShelfView {
                summary: &summary,
                cards: &cards,
                loaded: self.loaded,
                libraries_empty: self.libraries.is_empty(),
                sort: match self.state.library_sort {
                    LibrarySort::Updated => ShelfSort::Updated,
                    LibrarySort::Name => ShelfSort::Name,
                    LibrarySort::Count => ShelfSort::Count,
                },
            }),
        };
        ui::knowledge::screen::render(theme, &view, action_handler(cx))
    }

    fn render_book(&self, theme: &Theme, header: HeaderView<'_>, cx: &mut Context<Self>) -> Div {
        let Some(library) = self.current_library() else {
            let view = KnowledgeView {
                header,
                body: BodyView::Book(BookView::Empty),
            };
            return ui::knowledge::screen::render(theme, &view, action_handler(cx));
        };

        let own = own_files(library);
        let filtered = filter_files(
            &own,
            &self.state.query,
            self.state.status,
            self.state.folder.as_deref(),
        );
        let (page, paged) = paged_files(&filtered, self.state.file_page);
        let (total, ready, busy, flag) = file_counts(&own);

        let doc_path = self.state.doc_path.as_deref();
        let folders: Vec<String> = paged.iter().map(file_folder).collect();
        let metas: Vec<String> = paged
            .iter()
            .map(|file| {
                format!(
                    "{} · {}",
                    file_type(file).label(),
                    format_bytes(file.size as f64)
                )
            })
            .collect();
        let rows: Vec<ChapterRowView<'_>> = paged
            .iter()
            .zip(&folders)
            .zip(&metas)
            .map(|((file, folder), meta)| {
                let status = file_status(file);
                ChapterRowView {
                    path: &file.path,
                    name: file_name(file),
                    status: status.label(),
                    failed: status == KnowledgeFileStatus::Failed,
                    folder,
                    meta,
                    selected: doc_path == Some(file.path.as_str()),
                }
            })
            .collect();

        let from = if filtered.is_empty() {
            0
        } else {
            (page - 1) * 20 + 1
        };
        let to = (page * 20).min(filtered.len());
        let range = format!("显示 {from}–{to} / {}", filtered.len());
        let page_label = format!("第 {page} 页");
        let pager = PagerView {
            range: &range,
            page: &page_label,
        };
        let chapters = if own.is_empty() {
            ChapterListView::EmptyLibrary
        } else if paged.is_empty() {
            ChapterListView::NoMatch
        } else {
            ChapterListView::Paged { rows: &rows, pager }
        };

        let import_job = self.imports.get(&library.id);
        let import_line = import_job.map(|job| {
            format!(
                "{}：{} / {}",
                job.stage.label(),
                job.processed,
                job.total
            )
        });
        let import_current = import_job
            .map(|job| job.current.as_str())
            .filter(|current| !current.is_empty());
        let import = import_line.as_deref().map(|line| ImportBannerView {
            line,
            current: import_current,
        });

        let toc = TocView {
            total,
            ready,
            busy,
            flag,
            status: match self.state.status {
                StatusFilter::All => StatusTab::All,
                StatusFilter::Ready => StatusTab::Ready,
                StatusFilter::Busy => StatusTab::Busy,
                StatusFilter::Flag => StatusTab::Flag,
            },
            import,
            chapters,
        };

        self.with_reader(library, |reader| {
            let view = KnowledgeView {
                header,
                body: BodyView::Book(BookView::Open(OpenBookView {
                    library_id: &library.id,
                    toc,
                    reader,
                })),
            };
            ui::knowledge::screen::render(theme, &view, action_handler(cx))
        })
    }

    /// 把当前章节与预览状态投影成阅读页视图；临时文案在回调返回前保持存活。
    fn with_reader<R>(
        &self,
        library: &KnowledgeLibrary,
        build: impl FnOnce(ReaderView<'_>) -> R,
    ) -> R {
        let Some(path) = self.state.doc_path.as_deref() else {
            return build(ReaderView::NoChapter);
        };
        let Some(file) = library.files.iter().find(|file| file.path == path) else {
            return build(ReaderView::MissingFile);
        };

        let folder = file_folder(file);
        let kicker = if folder.is_empty() {
            library.name.clone()
        } else {
            format!("{} · {}", library.name, group_label(&folder))
        };
        let meta = format!(
            "{} · {} · 更新于 {}",
            file_type(file).label(),
            format_bytes(file.size as f64),
            format_when(file.updated_at.or(file.opened_at), now_millis())
        );
        let footer = format!(
            "{} · {} 个切片 · {} 条向量",
            file.path,
            file_chunks(file),
            file_vectors(file)
        );
        let content = match &self.preview {
            PreviewState::Idle => ReaderContentView::Empty,
            PreviewState::Loading { path: loading } if loading == path => {
                ReaderContentView::Loading
            }
            PreviewState::Ready { path: ready, text } if ready == path => {
                ReaderContentView::Ready(text.as_str())
            }
            PreviewState::Failed { path: failed, message } if failed == path => {
                ReaderContentView::Failed(message.as_str())
            }
            _ => ReaderContentView::Empty,
        };
        build(ReaderView::Open(ChapterReaderView {
            kicker: &kicker,
            title: file_name(file),
            meta: &meta,
            content,
            footer: &footer,
            path: &file.path,
        }))
    }

    fn render_search(&self, theme: &Theme, header: HeaderView<'_>, cx: &mut Context<Self>) -> Div {
        let hits: Vec<SearchHitView<'_>> = visible_hits(&self.search)
            .iter()
            .map(|hit| SearchHitView {
                title: &hit.title,
                snippet: &hit.snippet,
                score: hit.score,
                library_name: &hit.library_name,
                path: &hit.path,
            })
            .collect();
        let search = match &self.search {
            SearchState::Idle => SearchView::Idle,
            SearchState::Searching { query, .. } => SearchView::Searching {
                query: query.as_str(),
            },
            SearchState::Failed { query, message, .. } => SearchView::Failed {
                query: query.as_str(),
                message: message.as_str(),
            },
            SearchState::Ready { query, elapsed, .. } => SearchView::Ready(SearchReadyView {
                query: query.as_str(),
                elapsed: *elapsed,
                hits: &hits,
            }),
        };
        let view = KnowledgeView {
            header,
            body: BodyView::Search(search),
        };
        ui::knowledge::screen::render(theme, &view, action_handler(cx))
    }
}

impl Render for Screen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::from_appearance(window.appearance());
        let title = match self.state.view {
            WorkspaceView::Libraries => "知识库",
            WorkspaceView::Library => self
                .current_library()
                .map(|library| library.name.as_str())
                .unwrap_or("书架"),
            WorkspaceView::Search => "检索书架",
        };
        let note = self.header_note();
        let header = HeaderView {
            title,
            show_back: self.state.view != WorkspaceView::Libraries,
            show_search: self.state.view != WorkspaceView::Search,
            note: &note,
        };
        match self.state.view {
            WorkspaceView::Libraries => self.render_shelf(&theme, header, cx),
            WorkspaceView::Library => self.render_book(&theme, header, cx),
            WorkspaceView::Search => self.render_search(&theme, header, cx),
        }
    }
}

/// 动作回调只持有屏幕的弱引用，避免与视图元素形成引用环。
fn action_handler(
    cx: &mut Context<Screen>,
) -> impl Fn(KnowledgeAction, &mut Window, &mut App) + Clone + 'static {
    let this = cx.weak_entity();
    move |action, _window, cx| {
        let _ = this.update(cx, |this, cx| this.handle_action(action, cx));
    }
}

/// 当前 Unix 毫秒时间戳，用于书架与章节的相对时间文案。
fn now_millis() -> i64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}
