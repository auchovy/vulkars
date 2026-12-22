// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 编辑器屏幕：把 `gpui-monaco` 的编辑器实体接到 Vulkara 应用。
//!
//! 本模块只管显示、主题、diff 行标记与状态栏。文件读取与 git 基线读取由调用方
//! 完成后通过 [`Screen::open`] 传入；编辑后的文本用 [`Screen::text`] 取回，
//! 保存成功后调用 [`Screen::mark_saved`]，保存或基线变化后用
//! [`Screen::refresh_diff`] 重算 diff 标记。
//!
//! 外壳视觉位于 [`crate::editor::view`]，字体、状态栏与 diff 配色 token 位于
//! [`theme::editor`]。

use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui::{
    App, ClickEvent, Context, Entity, Focusable, Render, SharedString, Subscription, Window,
    prelude::*, px,
};
use gpui_monaco::options::{LineDecorationsWidth, RenderLineHighlight};
use gpui_monaco::text::LineEnding;
use gpui_monaco::{
    CodeEditor, CodeEditorEvent, DecorationId, EndOfLinePreference, TextModel, Theme,
};
use crate::editor::view::{EditorColors, EditorView};
use ::theme::editor as tokens;

use super::diff::{self, DiffSummary};
use super::theme;

/// 要打开到编辑器里的文件。
#[derive(Clone, Debug)]
pub struct OpenFile {
    /// 文件路径，用于显示名、语言推断与模型 URI。
    pub path: PathBuf,
    /// 文件当前内容。
    pub content: String,
    /// 可选的 git 基线文本；`None` 时不生成 diff 行标记。
    pub base: Option<String>,
}

impl OpenFile {
    pub fn new(path: impl Into<PathBuf>, content: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            content: content.into(),
            base: None,
        }
    }

    pub fn with_base(mut self, base: impl Into<String>) -> Self {
        self.base = Some(base.into());
        self
    }
}

/// 编辑器屏幕实体，由 `root.rs` 持有并在主内容区渲染。
pub struct Screen {
    editor: Option<Entity<CodeEditor>>,
    model: Option<Entity<TextModel>>,
    path: Option<PathBuf>,
    file_name: SharedString,
    location: Option<SharedString>,
    language: &'static str,
    theme: Arc<Theme>,
    summary: DiffSummary,
    decorations: Vec<DecorationId>,
    line_ending: &'static str,
    cursor_line: u32,
    cursor_column: u32,
    dirty: bool,
    close_requested: bool,
    /// 有未保存更改时是否显示关闭确认条。
    confirm_close: bool,
    /// 最近一次保存失败的原因。
    save_error: Option<String>,
    _subscription: Option<Subscription>,
}

impl Screen {
    pub fn new(_cx: &mut Context<Self>) -> Self {
        Self {
            editor: None,
            model: None,
            path: None,
            file_name: "未命名".into(),
            location: None,
            language: "Plain Text",
            theme: theme::dark_plus(),
            summary: DiffSummary::default(),
            decorations: Vec::new(),
            line_ending: "LF",
            cursor_line: 1,
            cursor_column: 1,
            dirty: false,
            close_requested: false,
            confirm_close: false,
            save_error: None,
            _subscription: None,
        }
    }

    /// 当前是否已打开文档。
    pub fn is_open(&self) -> bool {
        self.editor.is_some()
    }

    /// 当前文档的路径。
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// 打开文件并显示相对 `base` 的 diff 行标记。
    pub fn open(&mut self, file: OpenFile, window: &mut Window, cx: &mut Context<Self>) {
        let OpenFile {
            path,
            content,
            base,
        } = file;
        let (language_id, language_label) = language_for_path(&path);
        let uri = file_uri(&path);
        let model = cx.new(|_| {
            TextModel::new(&content)
                .with_language(language_id)
                .with_uri(uri.as_str())
        });
        let line_ending = model.read(cx).line_ending();

        let (decorations, summary) = match base.as_deref() {
            Some(base) => diff::decorations(model.read(cx), base),
            None => (Vec::new(), DiffSummary::default()),
        };
        self.decorations = model.update(cx, |model, cx| {
            model.delta_decorations_at(None, &[], decorations, cx)
        });
        self.summary = summary;

        if let Some(editor) = self.editor.clone() {
            editor.update(cx, |editor, cx| editor.set_model(model.clone(), cx));
        } else {
            let editor = self.create_editor(model.clone(), window, cx);
            self.editor = Some(editor);
        }
        self.model = Some(model);
        self.file_name = path
            .file_name()
            .map(|name| SharedString::from(name.to_string_lossy().into_owned()))
            .unwrap_or_else(|| "未命名".into());
        self.location = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .map(|parent| SharedString::from(parent.display().to_string()));
        self.path = Some(path);
        self.language = language_label;
        self.line_ending = line_ending_label(line_ending);
        self.cursor_line = 1;
        self.cursor_column = 1;
        self.dirty = false;
        self.confirm_close = false;
        self.save_error = None;
        self.focus(window, cx);
        cx.notify();
    }

    /// 关闭当前文档并回到空态。
    pub fn close(&mut self, cx: &mut Context<Self>) {
        self.editor = None;
        self.model = None;
        self.path = None;
        self.file_name = "未命名".into();
        self.location = None;
        self.language = "Plain Text";
        self.summary = DiffSummary::default();
        self.decorations.clear();
        self.line_ending = "LF";
        self.cursor_line = 1;
        self.cursor_column = 1;
        self.dirty = false;
        self.confirm_close = false;
        self.save_error = None;
        cx.notify();
    }

    /// 取走关闭请求；由根视图关闭编辑器后清除。
    pub fn take_close_requested(&mut self) -> bool {
        std::mem::take(&mut self.close_requested)
    }

    /// 点击关闭：有未保存更改时先显示确认条，否则直接请求关闭。
    fn request_close(&mut self, cx: &mut Context<Self>) {
        if self.dirty {
            self.confirm_close = true;
            self.save_error = None;
        } else {
            self.confirm_close = false;
            self.close_requested = true;
        }
        cx.notify();
    }

    /// 确认条中的“保存并关闭”：写回当前路径成功后请求关闭。
    fn save_and_close(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.path.clone() else {
            self.save_error = Some("当前文档没有可保存的路径。".to_owned());
            cx.notify();
            return;
        };
        let Some(text) = self.text(cx) else {
            self.save_error = Some("无法读取当前文档内容。".to_owned());
            cx.notify();
            return;
        };
        match std::fs::write(&path, text) {
            Ok(()) => {
                self.dirty = false;
                self.save_error = None;
                self.confirm_close = false;
                self.close_requested = true;
            }
            Err(error) => {
                self.save_error = Some(format!("保存失败：{error}"));
            }
        }
        cx.notify();
    }

    /// 确认条中的“不保存”：放弃未保存更改并请求关闭。
    fn discard_and_close(&mut self, cx: &mut Context<Self>) {
        self.confirm_close = false;
        self.save_error = None;
        self.close_requested = true;
        cx.notify();
    }

    /// 确认条中的“取消”：收起确认条，保留当前文档。
    fn cancel_close(&mut self, cx: &mut Context<Self>) {
        self.confirm_close = false;
        self.save_error = None;
        cx.notify();
    }

    /// 以新的基线重算 diff 行标记；`base` 为 `None` 时清空标记。
    ///
    /// 全量 diff 不跟随每次击键重算，避免大文件输入卡顿；调用方在保存或
    /// 基线更新后调用这里。
    pub fn refresh_diff(&mut self, base: Option<&str>, cx: &mut Context<Self>) {
        let Some(model) = self.model.clone() else {
            return;
        };
        let (decorations, summary) = match base {
            Some(base) => diff::decorations(model.read(cx), base),
            None => (Vec::new(), DiffSummary::default()),
        };
        let old = std::mem::take(&mut self.decorations);
        self.decorations = model.update(cx, |model, cx| {
            model.delta_decorations_at(None, &old, decorations, cx)
        });
        self.summary = summary;
        cx.notify();
    }

    /// 当前文档文本（保留行尾与 BOM），供保存使用。
    pub fn text(&self, cx: &App) -> Option<String> {
        let model = self.model.as_ref()?.read(cx);
        Some(model.value(EndOfLinePreference::TextDefined, true))
    }

    /// 当前相对基线的 diff 统计。
    pub fn summary(&self) -> DiffSummary {
        self.summary
    }

    /// 文档自打开或上次保存后是否被编辑过。
    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// 保存成功后调用，清除标题栏的“已修改”标记。
    pub fn mark_saved(&mut self, cx: &mut Context<Self>) {
        if self.dirty || self.save_error.is_some() {
            self.dirty = false;
            self.save_error = None;
            cx.notify();
        }
    }

    /// 把键盘焦点交给编辑器。
    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(editor) = &self.editor {
            window.focus(&editor.focus_handle(cx), cx);
        }
    }

    fn create_editor(
        &mut self,
        model: Entity<TextModel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<CodeEditor> {
        let theme = Arc::clone(&self.theme);
        let editor = cx.new(|cx| {
            let mut editor = CodeEditor::new(model, window, cx);
            let mut options = editor.options().clone();
            options.font_family = tokens::FONT_FAMILY.into();
            options.font_size = px(tokens::FONT_SIZE);
            options.line_height = Some(px(tokens::LINE_HEIGHT));
            options.line_decorations_width = LineDecorationsWidth::Pixels(px(24.));
            options.render_line_highlight = RenderLineHighlight::Line;
            editor.update_options(options, cx);
            editor.set_theme(theme, cx);
            editor
        });
        self._subscription = Some(
            cx.subscribe(&editor, |this, _, event: &CodeEditorEvent, cx| {
                this.handle_editor_event(event, cx)
            }),
        );
        editor
    }

    fn handle_editor_event(&mut self, event: &CodeEditorEvent, cx: &mut Context<Self>) {
        match event {
            CodeEditorEvent::SelectionsChanged(change) => {
                let (line, column) = change.selection.head.to_monaco();
                if (self.cursor_line, self.cursor_column) != (line, column) {
                    self.cursor_line = line;
                    self.cursor_column = column;
                    cx.notify();
                }
            }
            CodeEditorEvent::ModelContentChanged(change) => {
                let line_ending = line_ending_label(change.eol);
                if !self.dirty || self.line_ending != line_ending {
                    self.dirty = true;
                    self.line_ending = line_ending;
                    cx.notify();
                }
            }
            _ => {}
        }
    }
}

fn editor_colors(theme: &Theme) -> EditorColors {
    let colors = &theme.colors;
    EditorColors {
        background: colors.background,
        widget_background: colors.widget_background,
        widget_border: colors.widget_border,
        foreground: colors.foreground,
        widget_foreground: colors.widget_foreground,
        line_number: colors.line_number,
    }
}

fn line_ending_label(line_ending: LineEnding) -> &'static str {
    match line_ending {
        LineEnding::Lf => "LF",
        LineEnding::Crlf => "CRLF",
    }
}

fn language_for_path(path: &Path) -> (&'static str, &'static str) {
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase);
    match extension.as_deref() {
        Some("rs") => ("rust", "Rust"),
        Some("js" | "mjs" | "cjs" | "jsx") => ("javascript", "JavaScript"),
        Some("ts" | "mts" | "cts") => ("typescript", "TypeScript"),
        Some("tsx") => ("typescriptreact", "TypeScript React"),
        Some("json" | "jsonc" | "json5") => ("json", "JSON"),
        Some("yaml" | "yml") => ("yaml", "YAML"),
        Some("toml") => ("toml", "TOML"),
        Some("md" | "markdown" | "mdown" | "mkd") => ("markdown", "Markdown"),
        Some("html" | "htm" | "xhtml") => ("html", "HTML"),
        Some("css") => ("css", "CSS"),
        _ => ("plaintext", "Plain Text"),
    }
}

/// 由本地路径生成规范的 `file://` URI，避免 `#` / `?` / `%` 被当成 URI 语法。
fn file_uri(path: &Path) -> String {
    let path = path.to_string_lossy().replace('\\', "/");
    let mut uri = String::with_capacity(path.len() + 8);
    uri.push_str("file://");
    if !path.starts_with('/') {
        uri.push('/');
    }
    for ch in path.chars() {
        match ch {
            '%' => uri.push_str("%25"),
            '#' => uri.push_str("%23"),
            '?' => uri.push_str("%3F"),
            _ => uri.push(ch),
        }
    }
    uri
}

impl Render for Screen {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = editor_colors(&self.theme);
        let Some(editor) = &self.editor else {
            return crate::editor::view::empty(&colors);
        };
        let on_close = cx.listener(|screen, _: &ClickEvent, _, cx| {
            screen.request_close(cx);
        });
        let confirm = self.confirm_close.then(|| crate::editor::view::CloseConfirm {
            error: self.save_error.as_deref(),
            on_save: Box::new(cx.listener(|screen, _: &ClickEvent, _, cx| {
                screen.save_and_close(cx);
            })),
            on_discard: Box::new(cx.listener(|screen, _: &ClickEvent, _, cx| {
                screen.discard_and_close(cx);
            })),
            on_cancel: Box::new(cx.listener(|screen, _: &ClickEvent, _, cx| {
                screen.cancel_close(cx);
            })),
        });
        let view = EditorView {
            file_name: self.file_name.as_ref(),
            location: self.location.as_ref().map(|location| location.as_ref()),
            dirty: self.dirty,
            added: self.summary.added,
            removed: self.summary.removed,
            modified: self.summary.modified,
            cursor_line: self.cursor_line,
            cursor_column: self.cursor_column,
            line_ending: self.line_ending,
            language: self.language,
            theme_name: theme::NAME,
            colors,
        };
        crate::editor::view::render(&view, editor.clone(), on_close, confirm)
    }
}
