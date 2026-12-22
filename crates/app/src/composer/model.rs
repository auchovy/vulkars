// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 输入区纯状态模型：草稿、光标与选区、附件、历史、提交队列与模型选择。
//!
//! 对应 Electron 侧的 `packages/app/src/composer/history/entry.ts`、
//! `attachments/attachments.ts`、`session/composer/queue-machine.ts` 与
//! `composer/adapter.ts`。这里不依赖 GPUI，方便单测。

use std::ops::Range;

use base64::Engine;
use protocol::model::{ModelInfo, ModelRef, ModelStatus, TokenUsage, UNKNOWN_CONTEXT_WINDOW};
use protocol::session::SessionStats;
use serde_json::{Value, json};

/// 历史保留条数，对应 `history/entry.ts` 的 `MAX_HISTORY`。
const MAX_HISTORY: usize = 100;

/// 多行草稿文本与简化光标/选区；字符偏移按 Unicode 标量计数。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Draft {
    text: String,
    cursor: usize,
    anchor: usize,
}

impl Draft {
    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn cursor(&self) -> usize {
        self.cursor
    }

    pub fn char_count(&self) -> usize {
        self.text.chars().count()
    }

    pub fn line_count(&self) -> usize {
        self.text.split('\n').count()
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// 选区方向是否反向：插入点在锚点之前。
    pub fn selection_reversed(&self) -> bool {
        self.anchor > self.cursor
    }

    /// 非空选区；`anchor == cursor` 时为 `None`。
    pub fn selection_range(&self) -> Option<Range<usize>> {
        let (start, end) = if self.anchor <= self.cursor {
            (self.anchor, self.cursor)
        } else {
            (self.cursor, self.anchor)
        };
        (start != end).then_some(start..end)
    }

    pub fn set_text(&mut self, text: impl Into<String>) {
        self.text = normalize_newlines(&text.into());
        self.cursor = self.char_count();
        self.anchor = self.cursor;
    }

    pub fn clear(&mut self) {
        self.text.clear();
        self.cursor = 0;
        self.anchor = 0;
    }

    pub fn set_cursor(&mut self, cursor: usize) {
        let cursor = cursor.min(self.char_count());
        self.cursor = cursor;
        self.anchor = cursor;
    }

    pub fn set_selection(&mut self, anchor: usize, cursor: usize) {
        let count = self.char_count();
        self.anchor = anchor.min(count);
        self.cursor = cursor.min(count);
    }

    /// 选区锚点；没有选区时与光标重合。
    pub fn selection_anchor(&self) -> usize {
        self.anchor
    }

    /// 双击选中的词范围：连续字母数字、下划线或非 ASCII 字符。
    pub fn word_range_at(&self, index: usize) -> Range<usize> {
        let chars: Vec<char> = self.text.chars().collect();
        if chars.is_empty() {
            return 0..0;
        }
        let index = index.min(chars.len());
        let probe = if index == chars.len() {
            index - 1
        } else {
            index
        };
        if !is_word_char(chars[probe]) {
            let start = index.min(probe);
            return start..start + 1;
        }
        let mut start = probe;
        while start > 0 && is_word_char(chars[start - 1]) {
            start -= 1;
        }
        let mut end = probe + 1;
        while end < chars.len() && is_word_char(chars[end]) {
            end += 1;
        }
        start..end
    }

    /// 三击选中的整行范围（不含换行符）。
    pub fn line_range_at(&self, index: usize) -> Range<usize> {
        let chars: Vec<char> = self.text.chars().collect();
        let index = index.min(chars.len());
        let mut start = index;
        while start > 0 && chars[start - 1] != '\n' {
            start -= 1;
        }
        let mut end = index;
        while end < chars.len() && chars[end] != '\n' {
            end += 1;
        }
        start..end
    }

    pub fn select_all(&mut self) {
        self.anchor = 0;
        self.cursor = self.char_count();
    }

    /// 在光标处插入文本（有选区时先替换选区），并把光标移到插入内容末尾。
    pub fn insert(&mut self, value: &str) {
        let range = self.selection_range().unwrap_or(self.cursor..self.cursor);
        let normalized = normalize_newlines(value);
        let start = byte_index(&self.text, range.start);
        let end = byte_index(&self.text, range.end);
        self.text.replace_range(start..end, &normalized);
        let cursor = range.start + normalized.chars().count();
        self.cursor = cursor;
        self.anchor = cursor;
    }

    /// 用 `value` 替换字符区间 `[start, end)`，并把光标放到替换文本末尾。
    pub fn replace_range(&mut self, start: usize, end: usize, value: &str) -> bool {
        if start > end || end > self.char_count() {
            return false;
        }
        let normalized = normalize_newlines(value);
        let byte_start = byte_index(&self.text, start);
        let byte_end = byte_index(&self.text, end);
        self.text.replace_range(byte_start..byte_end, &normalized);
        let cursor = start + normalized.chars().count();
        self.cursor = cursor;
        self.anchor = cursor;
        true
    }

    pub fn backspace(&mut self) -> bool {
        if let Some(range) = self.selection_range() {
            return self.replace_range(range.start, range.end, "");
        }
        if self.cursor == 0 {
            return false;
        }
        self.replace_range(self.cursor - 1, self.cursor, "")
    }

    pub fn delete(&mut self) -> bool {
        if let Some(range) = self.selection_range() {
            return self.replace_range(range.start, range.end, "");
        }
        if self.cursor >= self.char_count() {
            return false;
        }
        self.replace_range(self.cursor, self.cursor + 1, "")
    }

    pub fn move_left(&mut self, extend: bool) {
        if !extend {
            if let Some(range) = self.selection_range() {
                self.cursor = range.start;
                self.anchor = range.start;
                return;
            }
        }
        self.move_to(self.cursor.saturating_sub(1), extend);
    }

    pub fn move_right(&mut self, extend: bool) {
        if !extend {
            if let Some(range) = self.selection_range() {
                self.cursor = range.end;
                self.anchor = range.end;
                return;
            }
        }
        self.move_to(self.cursor + 1, extend);
    }

    pub fn move_home(&mut self, extend: bool) {
        let target = self.line_start();
        self.move_to(target, extend);
    }

    pub fn move_end(&mut self, extend: bool) {
        let target = self.line_end();
        self.move_to(target, extend);
    }

    /// 上移一行；已在首行（且没有可折叠的选区）时返回 `false`。
    pub fn move_up(&mut self, extend: bool) -> bool {
        self.move_vertical(-1, extend)
    }

    /// 下移一行；已在末行（且没有可折叠的选区）时返回 `false`。
    pub fn move_down(&mut self, extend: bool) -> bool {
        self.move_vertical(1, extend)
    }

    fn move_vertical(&mut self, direction: isize, extend: bool) -> bool {
        if !extend {
            if let Some(range) = self.selection_range() {
                let edge = if direction < 0 {
                    range.start
                } else {
                    range.end
                };
                self.cursor = edge;
                self.anchor = edge;
                return true;
            }
        }
        let Some(target) = self.vertical_target(direction) else {
            return false;
        };
        self.move_to(target, extend);
        true
    }

    /// 同列上下移动的目标字符位置；按逻辑行计算，越界时返回 `None`。
    fn vertical_target(&self, direction: isize) -> Option<usize> {
        let chars: Vec<char> = self.text.chars().collect();
        let start = self.line_start();
        let end = self.line_end();
        let column = self.cursor.saturating_sub(start);
        if direction < 0 {
            if start == 0 {
                return None;
            }
            let previous_end = start - 1;
            let previous_start = chars[..previous_end]
                .iter()
                .rposition(|ch| *ch == '\n')
                .map_or(0, |index| index + 1);
            Some(previous_start + column.min(previous_end - previous_start))
        } else {
            if end >= chars.len() {
                return None;
            }
            let next_start = end + 1;
            let next_end = chars[next_start..]
                .iter()
                .position(|ch| *ch == '\n')
                .map_or(chars.len(), |offset| next_start + offset);
            Some(next_start + column.min(next_end - next_start))
        }
    }

    fn move_to(&mut self, target: usize, extend: bool) {
        let target = target.min(self.char_count());
        self.cursor = target;
        if !extend {
            self.anchor = target;
        }
    }

    fn line_start(&self) -> usize {
        self.text
            .chars()
            .take(self.cursor)
            .enumerate()
            .filter(|(_, ch)| *ch == '\n')
            .map(|(index, _)| index + 1)
            .last()
            .unwrap_or(0)
    }

    fn line_end(&self) -> usize {
        self.text
            .chars()
            .skip(self.cursor)
            .position(|ch| ch == '\n')
            .map_or(self.char_count(), |offset| self.cursor + offset)
    }
}

fn is_word_char(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

fn normalize_newlines(value: &str) -> String {
    if !value.contains('\r') {
        return value.to_string();
    }
    value.replace("\r\n", "\n").replace('\r', "\n")
}

fn byte_index(text: &str, char_index: usize) -> usize {
    text.char_indices()
        .nth(char_index)
        .map_or(text.len(), |(byte, _)| byte)
}

/// 已提交草稿的历史记录，索引 0 为最新一条。
#[derive(Clone, Debug, Default)]
pub struct History {
    entries: Vec<String>,
    cursor: Option<usize>,
    stash: String,
}

impl History {
    pub fn entries(&self) -> &[String] {
        &self.entries
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// 当前是否正在浏览历史条目。
    pub fn is_navigating(&self) -> bool {
        self.cursor.is_some()
    }

    /// 记录一条已提交草稿；仅含空白时忽略，与最新一条重复时忽略，最多保留 100 条。
    pub fn record(&mut self, text: &str) {
        if text.trim().is_empty() {
            return;
        }
        if self.entries.first().map(String::as_str) == Some(text) {
            self.reset_navigation();
            return;
        }
        self.entries.insert(0, text.to_string());
        self.entries.truncate(MAX_HISTORY);
        self.reset_navigation();
    }

    /// 上翻到更早一条；首次上翻暂存 `current`，已在最旧一条时返回 `None`。
    pub fn previous(&mut self, current: &str) -> Option<String> {
        if self.entries.is_empty() {
            return None;
        }
        let index = match self.cursor {
            None => {
                self.stash = current.to_string();
                0
            }
            Some(index) if index + 1 < self.entries.len() => index + 1,
            Some(_) => return None,
        };
        self.cursor = Some(index);
        Some(self.entries[index].clone())
    }

    /// 下翻到更近一条；翻过最新一条时恢复上翻前暂存的草稿。
    pub fn next(&mut self) -> Option<String> {
        let index = self.cursor?;
        if index == 0 {
            self.cursor = None;
            return Some(std::mem::take(&mut self.stash));
        }
        self.cursor = Some(index - 1);
        Some(self.entries[index - 1].clone())
    }

    fn reset_navigation(&mut self) {
        self.cursor = None;
        self.stash.clear();
    }
}

/// 内联媒体大小上限：超过后改走文件路径。
pub const MAX_INLINE_BYTES: u64 = 20 * 1024 * 1024;

/// 附件在输入区里的展示类别。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttachmentKind {
    File,
    Image,
    Document,
}

impl AttachmentKind {
    /// 按扩展名划分：图片和文档使用占位样式，其余按普通文件展示。
    pub fn from_name(name: &str) -> Self {
        let extension = name
            .rsplit_once('.')
            .map(|(_, extension)| extension.to_lowercase());
        match extension.as_deref() {
            Some(
                "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "svg" | "ico" | "heic" | "tif"
                | "tiff",
            ) => Self::Image,
            Some(
                "pdf" | "doc" | "docx" | "md" | "txt" | "rtf" | "xls" | "xlsx" | "csv" | "ppt"
                | "pptx",
            ) => Self::Document,
            _ => Self::File,
        }
    }
}

/// 附件上传状态。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UploadState {
    Ready,
    Uploading(u8),
    Failed,
}

/// 附件载荷：模型原生媒体直接内联字节，其余文件只传路径。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AttachmentSource {
    Path { path: String },
    Inline { mime: String, bytes: Vec<u8> },
}

/// 一条待随消息发送的附件。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attachment {
    pub id: u64,
    pub name: String,
    pub kind: AttachmentKind,
    pub size: u64,
    pub upload: UploadState,
    pub source: AttachmentSource,
}

impl Attachment {
    /// 附件的 MIME 类型：内联载荷直接取记录值，路径按扩展名推断。
    pub fn mime(&self) -> String {
        match &self.source {
            AttachmentSource::Inline { mime, .. } => mime.clone(),
            AttachmentSource::Path { path } => mime_for_name(path).to_owned(),
        }
    }

    /// 转成提示词协议里的文件描述。
    pub fn prompt_file(&self) -> PromptFile {
        let mime = self.mime();
        let uri = match &self.source {
            AttachmentSource::Inline { mime, bytes } => {
                let encoded = base64::engine::general_purpose::STANDARD.encode(bytes);
                format!("data:{mime};base64,{encoded}")
            }
            AttachmentSource::Path { path } => file_uri(path),
        };
        PromptFile {
            uri,
            mime,
            name: self.name.clone(),
        }
    }
}

/// 原生内联媒体扩展名对应的 MIME；只有这些格式和 PDF 走内联。
pub fn inline_mime_for_name(name: &str) -> Option<&'static str> {
    let extension = name.rsplit_once('.').map(|(_, ext)| ext.to_lowercase())?;
    match extension.as_str() {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "gif" => Some("image/gif"),
        "webp" => Some("image/webp"),
        "pdf" => Some("application/pdf"),
        _ => None,
    }
}

/// 按文件名推断 MIME，供附件展示与路径附件发送使用。
pub fn mime_for_name(name: &str) -> &'static str {
    let Some((_, extension)) = name.rsplit_once('.') else {
        return "application/octet-stream";
    };
    match extension.to_lowercase().as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "svg" => "image/svg+xml",
        "ico" => "image/x-icon",
        "heic" => "image/heic",
        "tif" | "tiff" => "image/tiff",
        "pdf" => "application/pdf",
        "json" | "ld+json" => "application/json",
        "toml" => "application/toml",
        "yaml" | "yml" => "application/yaml",
        "xml" => "application/xml",
        "zip" => "application/zip",
        "doc" => "application/msword",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xls" => "application/vnd.ms-excel",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "ppt" => "application/vnd.ms-powerpoint",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "txt" | "md" | "rs" | "ts" | "tsx" | "js" | "jsx" | "css" | "html" | "csv" | "log"
        | "sh" | "py" | "go" | "java" | "c" | "h" | "cpp" | "hpp" | "sql" => "text/plain",
        _ => "application/octet-stream",
    }
}

/// 把本地路径编码为 `file://` URI。
fn file_uri(path: &str) -> String {
    let normalized = path.replace('\\', "/");
    let mut uri = String::from("file://");
    if !normalized.starts_with('/') {
        uri.push('/');
    }
    for byte in normalized.bytes() {
        if byte.is_ascii_alphanumeric()
            || matches!(byte, b'/' | b'-' | b'_' | b'.' | b'~' | b':')
        {
            uri.push(char::from(byte));
        } else {
            uri.push_str(&format!("%{byte:02X}"));
        }
    }
    uri
}

/// 附件列表，按添加顺序保存并按路径或内容阻止重复。
#[derive(Clone, Debug, Default)]
pub struct Attachments {
    items: Vec<Attachment>,
    next_id: u64,
}

impl Attachments {
    pub fn items(&self) -> &[Attachment] {
        &self.items
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// 添加附件；名称为空、路径相同或内容相同时返回 `None`。
    pub fn add(&mut self, name: &str, size: u64, source: AttachmentSource) -> Option<u64> {
        let name = name.trim();
        if name.is_empty() {
            return None;
        }
        let duplicate = self.items.iter().any(|item| match (&item.source, &source) {
            (AttachmentSource::Path { path: left }, AttachmentSource::Path { path: right }) => {
                left == right
            }
            (
                AttachmentSource::Inline {
                    mime: left_mime,
                    bytes: left_bytes,
                },
                AttachmentSource::Inline {
                    mime: right_mime,
                    bytes: right_bytes,
                },
            ) => left_mime == right_mime && left_bytes == right_bytes,
            _ => false,
        });
        if duplicate {
            return None;
        }
        self.next_id += 1;
        let id = self.next_id;
        self.items.push(Attachment {
            id,
            name: name.to_string(),
            kind: AttachmentKind::from_name(name),
            size,
            upload: UploadState::Ready,
            source,
        });
        Some(id)
    }

    pub fn remove(&mut self, id: u64) -> bool {
        let before = self.items.len();
        self.items.retain(|item| item.id != id);
        self.items.len() != before
    }

    /// 更新上传状态；百分比限制在 0..=100。
    pub fn set_upload(&mut self, id: u64, upload: UploadState) -> bool {
        let Some(item) = self.items.iter_mut().find(|item| item.id == id) else {
            return false;
        };
        item.upload = match upload {
            UploadState::Uploading(percent) => UploadState::Uploading(percent.min(100)),
            other => other,
        };
        true
    }

    pub fn complete(&mut self, id: u64) -> bool {
        self.set_upload(id, UploadState::Ready)
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }
}

/// 一条引用：用户从回答中选中的文本及来源说明。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Quote {
    pub id: u64,
    pub text: String,
    pub subject: Option<String>,
}

impl Quote {
    /// 生成发送给模型的引用前缀，每行加 `> ` 防止引用内容越界。
    pub fn format(&self) -> String {
        let subject = self.subject.as_deref().unwrap_or("对话中更早");
        let body = self
            .text
            .lines()
            .map(|line| format!("> {line}"))
            .collect::<Vec<_>>()
            .join("\n");
        format!("用户引用了以下来自{subject}的内容：\n{body}")
    }

    /// 输入区 chip 上显示的首行摘要。
    pub fn preview(&self) -> &str {
        self.text.lines().next().unwrap_or("")
    }
}

/// 引用列表，按添加顺序保存并阻止重复引用同一段文本。
#[derive(Clone, Debug, Default)]
pub struct Quotes {
    items: Vec<Quote>,
    next_id: u64,
}

impl Quotes {
    pub fn items(&self) -> &[Quote] {
        &self.items
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// 添加一条引用；文本为空或已存在相同引用时返回 `None`。
    pub fn add(&mut self, text: &str, subject: Option<&str>) -> Option<u64> {
        let text = text.trim();
        if text.is_empty() {
            return None;
        }
        let subject = subject
            .map(str::trim)
            .filter(|subject| !subject.is_empty())
            .map(str::to_owned);
        if self
            .items
            .iter()
            .any(|item| item.text == text && item.subject == subject)
        {
            return None;
        }
        self.next_id += 1;
        let id = self.next_id;
        self.items.push(Quote {
            id,
            text: text.to_owned(),
            subject,
        });
        Some(id)
    }

    pub fn remove(&mut self, id: u64) -> bool {
        let before = self.items.len();
        self.items.retain(|item| item.id != id);
        self.items.len() != before
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }

    /// 用空行拼接全部引用。
    pub fn format(&self) -> String {
        self.items
            .iter()
            .map(Quote::format)
            .collect::<Vec<_>>()
            .join("\n\n")
    }
}

/// 提示词协议中的文件描述。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PromptFile {
    pub uri: String,
    pub mime: String,
    pub name: String,
}

impl PromptFile {
    pub fn to_value(&self) -> Value {
        json!({
            "uri": self.uri,
            "mime": self.mime,
            "name": self.name,
        })
    }
}

/// 一条已提交、等待根视图发往服务端的提示词。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SubmittedPrompt {
    pub text: String,
    pub files: Vec<PromptFile>,
}

impl SubmittedPrompt {
    pub fn has_files(&self) -> bool {
        !self.files.is_empty()
    }

    pub fn file_values(&self) -> Vec<Value> {
        self.files.iter().map(PromptFile::to_value).collect()
    }
}

/// 提交队列状态：空闲、提交中、流式输出与已排队。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SubmissionState {
    #[default]
    Idle,
    Submitting,
    Streaming,
    Queued,
}

impl SubmissionState {
    /// 发送键被按下后的状态：空闲进入提交，输出中或已排队则转入排队。
    pub fn on_submit(self) -> Self {
        match self {
            Self::Idle => Self::Submitting,
            Self::Streaming | Self::Queued => Self::Queued,
            Self::Submitting => Self::Submitting,
        }
    }

    /// 服务端接受提交后转入流式输出。
    pub fn on_accepted(self) -> Self {
        match self {
            Self::Submitting => Self::Streaming,
            other => other,
        }
    }

    /// 本轮输出结束：排队的下一条接续提交，否则回到空闲。
    pub fn on_stream_finished(self) -> Self {
        match self {
            Self::Streaming => Self::Idle,
            Self::Queued => Self::Submitting,
            other => other,
        }
    }

    /// 用户中止后回到空闲。
    pub fn on_stop(self) -> Self {
        Self::Idle
    }

    /// 提交、输出或排队中。
    pub fn is_active(self) -> bool {
        !matches!(self, Self::Idle)
    }

    /// 输出进行中时发送键变为中止按钮。
    pub fn can_stop(self) -> bool {
        matches!(self, Self::Streaming | Self::Queued)
    }
}

/// 输入框模型选择器中的一个候选模型及其可用变体。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelOption {
    pub provider_id: String,
    pub id: String,
    pub name: String,
    /// 模型声明的变体 ID，不含默认档位。
    pub variants: Vec<String>,
    /// 当前变体 ID；`"default"` 表示不指定变体。
    pub variant: String,
    /// 上下文窗口上限（token）。
    pub context_limit: u64,
    /// 单次回复输出上限（token）。
    pub output_limit: u64,
    /// 是否已弃用；弃用模型不再作为上下文预算的测量上限来源。
    pub deprecated: bool,
}

/// 输入区底部状态行展示的提示词来源字符数。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StatusPromptChars {
    pub system: u64,
    pub history: u64,
    pub tool_results: u64,
}

/// 上下文窗口预算拆分视图。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContextStatusView {
    pub limit: u64,
    pub used: u64,
    pub output: u64,
    pub safety: u64,
    pub percent: u32,
    pub split: StatusPromptChars,
}

/// 输入区底部状态行的数据快照。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ComposerStatusView {
    pub stats: SessionStats,
    pub tokens: TokenUsage,
    pub context: Option<ContextStatusView>,
}

/// 按旧版上下文预算算法计算窗口占用、输出预留与安全余量。
///
/// `measured` 是最近一次实测的提示词 token；`limit` 为测量该步骤的模型上下文上限
/// （未配置时按 [`UNKNOWN_CONTEXT_WINDOW`] 估算），`output_limit` 为同一模型的
/// 输出上限（为 0 时回退到 32k）。
pub fn context_status_view(
    limit: u64,
    output_limit: u64,
    measured: u64,
    split: StatusPromptChars,
) -> Option<ContextStatusView> {
    if measured == 0 {
        return None;
    }
    let limit = if limit == 0 {
        UNKNOWN_CONTEXT_WINDOW
    } else {
        limit
    };
    let limit_i = limit as i128;
    let measured_i = measured as i128;
    let used_i = measured_i.min(limit_i);
    let requested = if output_limit > 0 {
        output_limit.min(256_000)
    } else {
        32_000
    };
    let room = (limit_i * 99 / 100) - measured_i;
    let output_i = (requested as i128)
        .min(limit_i)
        .min((limit_i - used_i).max(0))
        .min(room.max(1_024));
    let safety_i = (limit_i - used_i - output_i).max(0);
    let used = used_i.max(0) as u64;
    let output = output_i.max(0) as u64;
    let safety = safety_i as u64;
    let percent = ((used as f64 / limit as f64) * 100.0)
        .round()
        .clamp(0.0, 100.0) as u32;
    Some(ContextStatusView {
        limit,
        used,
        output,
        safety,
        percent,
        split,
    })
}

impl ModelOption {
    pub fn matches(&self, provider_id: &str, id: &str) -> bool {
        self.provider_id == provider_id && self.id == id
    }

    pub fn display_name(&self) -> &str {
        if self.name.is_empty() {
            &self.id
        } else {
            &self.name
        }
    }

    /// 推理强度选项，首项固定为 `"default"`。
    pub fn variant_options(&self) -> Vec<&str> {
        let mut options = Vec::with_capacity(self.variants.len() + 1);
        options.push("default");
        options.extend(self.variants.iter().map(String::as_str));
        options
    }

    /// 是否存在默认档位之外的变体。
    pub fn has_variants(&self) -> bool {
        !self.variants.is_empty()
    }

    /// 当前变体在 [`variant_options`](Self::variant_options) 中的下标。
    pub fn variant_index(&self) -> usize {
        if self.variant == "default" {
            return 0;
        }
        self.variants
            .iter()
            .position(|item| *item == self.variant)
            .map_or(0, |index| index + 1)
    }

    /// 切换到指定变体；变体不存在或与当前相同返回 `false`。
    pub fn set_variant(&mut self, variant: &str) -> bool {
        if variant != "default" && !self.variants.iter().any(|item| item == variant) {
            return false;
        }
        if self.variant == variant {
            return false;
        }
        self.variant = variant.to_owned();
        true
    }

    pub fn model_ref(&self) -> ModelRef {
        let mut reference = ModelRef::new(self.provider_id.clone(), self.id.clone());
        reference.variant = (self.variant != "default").then(|| self.variant.clone());
        reference
    }
}

impl From<ModelInfo> for ModelOption {
    fn from(model: ModelInfo) -> Self {
        Self {
            provider_id: model.provider_id.as_str().to_owned(),
            id: model.id,
            name: model.name,
            variants: model
                .variants
                .into_iter()
                .map(|variant| variant.id)
                .collect(),
            variant: "default".to_owned(),
            context_limit: model.limit.context,
            output_limit: model.limit.output,
            deprecated: model.status == ModelStatus::Deprecated,
        }
    }
}

/// 当前智能体与模型，以及各自的可选项。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Controls {
    pub agents: Vec<String>,
    pub agent: String,
    pub models: Vec<ModelOption>,
    pub model: Option<ModelOption>,
}

impl Default for Controls {
    fn default() -> Self {
        Self {
            agents: vec!["Auto".into(), "计划".into(), "构建".into()],
            agent: "Auto".into(),
            models: Vec::new(),
            model: None,
        }
    }
}

impl Controls {
    pub fn cycle_agent(&mut self) {
        cycle(&self.agents, &mut self.agent);
    }

    /// 当前选中智能体在候选中的下标。
    pub fn agent_index(&self) -> Option<usize> {
        self.agents.iter().position(|agent| agent == &self.agent)
    }

    /// 用服务端代理列表替换候选；当前选中仍可用时保留，否则回退到首个候选。
    pub fn set_agents(&mut self, agents: Vec<String>) {
        if agents.is_empty() {
            return;
        }
        if !agents.iter().any(|agent| agent == &self.agent) {
            self.agent = agents[0].clone();
        }
        self.agents = agents;
    }

    /// 用模型目录替换候选；当前选择仍可用时保留并迁移仍有效的变体，
    /// 否则回退到默认模型或首个候选。
    pub fn set_models(&mut self, models: Vec<ModelOption>, default: Option<ModelOption>) {
        let current = self.model.take();
        self.models = models;
        let selected = current
            .and_then(|current| {
                let mut selected = self
                    .models
                    .iter()
                    .find(|model| model.matches(&current.provider_id, &current.id))?
                    .clone();
                if current.variant != "default" {
                    selected.set_variant(&current.variant);
                }
                Some(selected)
            })
            .or_else(|| {
                default.and_then(|default| {
                    self.models
                        .iter()
                        .find(|model| model.matches(&default.provider_id, &default.id))
                        .cloned()
                })
            })
            .or_else(|| self.models.first().cloned());
        if let Some(selected) = selected {
            self.sync_variant_to_models(&selected);
            self.model = Some(selected);
        }
    }

    /// 确认并选中模型，并把变体同步到候选列表中的同一模型。
    pub fn select_model(&mut self, model: ModelOption) {
        self.sync_variant_to_models(&model);
        self.model = Some(model);
    }

    /// 切换当前模型的变体并同步候选列表；变体无效或与当前相同时返回 `false`。
    pub fn set_model_variant(&mut self, variant: &str) -> bool {
        let Some(current) = self.model.as_mut() else {
            return false;
        };
        if !current.set_variant(variant) {
            return false;
        }
        let current = current.clone();
        self.sync_variant_to_models(&current);
        true
    }

    fn sync_variant_to_models(&mut self, model: &ModelOption) {
        if let Some(option) = self
            .models
            .iter_mut()
            .find(|option| option.matches(&model.provider_id, &model.id))
        {
            option.set_variant(&model.variant);
        }
    }
}

fn cycle(options: &[String], current: &mut String) {
    let Some(index) = options.iter().position(|option| option == current) else {
        if let Some(first) = options.first() {
            *current = first.clone();
        }
        return;
    };
    let next = (index + 1) % options.len();
    *current = options[next].clone();
}
