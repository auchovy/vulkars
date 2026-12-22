// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 语音模块的协议解码、纯逻辑模型与传输占位接口。
//! 对应 Electron `packages/app/src/voice/{protocol,gates,tail,search,replies,messages,handoff,transport}.ts`。

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value};

// ---------------------------------------------------------------------------
// 失败原因与说话人
// ---------------------------------------------------------------------------

/// 通话失败的四种原因；对应 `VoiceFailure["reason"]`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VoiceFailureReason {
    Unavailable,
    Microphone,
    Dropped,
    Connection,
}

impl VoiceFailureReason {
    pub fn message(self) -> &'static str {
        match self {
            Self::Unavailable => "语音通话需要在此服务器上配置 OpenAI API key。",
            Self::Microphone => "语音通话需要麦克风权限。",
            Self::Dropped => "通话已断开。",
            Self::Connection => "无法接通通话。",
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Unavailable => "unavailable",
            Self::Microphone => "microphone",
            Self::Dropped => "dropped",
            Self::Connection => "connection",
        }
    }
}

/// 通话传输失败。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VoiceFailure {
    pub reason: VoiceFailureReason,
}

impl VoiceFailure {
    pub fn new(reason: VoiceFailureReason) -> Self {
        Self { reason }
    }
}

impl std::fmt::Display for VoiceFailure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.reason.as_str())
    }
}

impl std::error::Error for VoiceFailure {}

/// 通话字幕的说话人。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VoiceSpeaker {
    User,
    Assistant,
}

impl VoiceSpeaker {
    /// 面板字幕里的角色标签。
    pub fn label(self) -> &'static str {
        match self {
            Self::User => "你：",
            Self::Assistant => "Vulkara：",
        }
    }

    /// 协议与转录里的角色名。
    pub fn role(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Assistant => "assistant",
        }
    }
}

// ---------------------------------------------------------------------------
// 协议解码（protocol.ts）
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct VoiceEvent {
    pub event_type: String,
    pub event_id: Option<String>,
    pub client_event_id: Option<String>,
    pub delta: Option<String>,
    pub delegation_id: Option<String>,
    pub delegation: Option<VoiceDelegationRoute>,
    pub event: Option<VoiceNestedEvent>,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct VoiceDelegationRoute {
    pub id: String,
    pub target: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct VoiceNestedEvent {
    pub event_type: String,
    /// 输出项事件在这里给出所属响应，而不是携带 `response` 对象。
    pub response_id: Option<String>,
    pub item: Option<VoiceItem>,
    pub response: Option<VoiceResponse>,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct VoiceItem {
    pub item_type: String,
    pub call_id: Option<String>,
    pub name: Option<String>,
    pub arguments: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct VoiceResponse {
    pub id: String,
    pub status: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct ToolCall {
    pub call_id: String,
    pub name: String,
    pub arguments: String,
}

/// 解析 Live 数据通道的一条 JSON 事件；不符合信封结构时返回 None。
pub fn decode_event(raw: &str) -> Option<VoiceEvent> {
    let value: Value = serde_json::from_str(raw).ok()?;
    let object = value.as_object()?;
    Some(VoiceEvent {
        event_type: required_string(object, "type").ok()?,
        event_id: optional_string(object, "event_id").ok()?,
        client_event_id: optional_string(object, "client_event_id").ok()?,
        delta: optional_string(object, "delta").ok()?,
        delegation_id: optional_nullable_string(object, "delegation_id").ok()?,
        delegation: match object.get("delegation") {
            None => None,
            Some(value) => {
                let source = value.as_object()?;
                Some(VoiceDelegationRoute {
                    id: required_string(source, "id").ok()?,
                    target: required_string(source, "target").ok()?,
                })
            }
        },
        event: match object.get("event") {
            None => None,
            Some(value) => {
                let source = value.as_object()?;
                let response_id = optional_string(source, "response_id").ok()?;
                let item = match source.get("item") {
                    None => None,
                    Some(value) => {
                        let source = value.as_object()?;
                        Some(VoiceItem {
                            item_type: required_string(source, "type").ok()?,
                            call_id: optional_string(source, "call_id").ok()?,
                            name: optional_string(source, "name").ok()?,
                            arguments: optional_string(source, "arguments").ok()?,
                        })
                    }
                };
                let response = match source.get("response") {
                    None => None,
                    Some(value) => {
                        let source = value.as_object()?;
                        Some(VoiceResponse {
                            id: required_string(source, "id").ok()?,
                            status: optional_string(source, "status").ok()?,
                        })
                    }
                };
                Some(VoiceNestedEvent {
                    event_type: required_string(source, "type").ok()?,
                    response_id,
                    item,
                    response,
                })
            }
        },
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VoiceDelivery {
    Steer,
    Kinbox,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct VoiceArguments {
    pub session_id: Option<String>,
    pub query: Option<String>,
    pub limit: Option<u32>,
    pub cursor: Option<String>,
    pub directory: Option<String>,
    pub title: Option<String>,
    pub text: Option<String>,
    pub delivery: Option<VoiceDelivery>,
    pub model: Option<String>,
    pub variant: Option<String>,
}

/// 解析工具调用参数；字段类型不符或 `limit` 越界时返回中文错误。
pub fn decode_arguments(raw: &str) -> Result<VoiceArguments, String> {
    let value: Value = serde_json::from_str(raw).map_err(|error| error.to_string())?;
    let object = value
        .as_object()
        .ok_or_else(|| "参数必须是 JSON 对象".to_string())?;
    let limit = match object.get("limit") {
        None => None,
        Some(Value::Number(number)) => {
            let parsed = number
                .as_f64()
                .ok_or_else(|| "limit 必须是数字".to_string())?;
            if parsed.fract() != 0.0 || !(1.0..=100.0).contains(&parsed) {
                return Err("limit 必须是 1 到 100 之间的整数".to_string());
            }
            Some(parsed as u32)
        }
        Some(_) => return Err("limit 必须是数字".to_string()),
    };
    let delivery = match object.get("delivery") {
        None => None,
        Some(Value::String(text)) => Some(match text.as_str() {
            "steer" => VoiceDelivery::Steer,
            "kinbox" => VoiceDelivery::Kinbox,
            _ => return Err("delivery 必须是 steer 或 kinbox".to_string()),
        }),
        Some(_) => return Err("delivery 必须是字符串".to_string()),
    };
    Ok(VoiceArguments {
        session_id: optional_string(object, "session_id")?,
        query: optional_string(object, "query")?,
        limit,
        cursor: optional_string(object, "cursor")?,
        directory: optional_string(object, "directory")?,
        title: optional_string(object, "title")?,
        text: optional_string(object, "text")?,
        delivery,
        model: optional_string(object, "model")?,
        variant: optional_string(object, "variant")?,
    })
}

fn required_string(object: &Map<String, Value>, key: &str) -> Result<String, String> {
    match object.get(key) {
        Some(Value::String(text)) => Ok(text.clone()),
        Some(_) => Err(format!("字段 {key} 必须是字符串")),
        None => Err(format!("缺少字段 {key}")),
    }
}

fn optional_string(object: &Map<String, Value>, key: &str) -> Result<Option<String>, String> {
    match object.get(key) {
        None => Ok(None),
        Some(Value::String(text)) => Ok(Some(text.clone())),
        Some(_) => Err(format!("字段 {key} 必须是字符串")),
    }
}

fn optional_nullable_string(
    object: &Map<String, Value>,
    key: &str,
) -> Result<Option<String>, String> {
    match object.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) => Ok(Some(text.clone())),
        Some(_) => Err(format!("字段 {key} 必须是字符串或 null")),
    }
}

// ---------------------------------------------------------------------------
// 传输占位接口（transport.ts）
// ---------------------------------------------------------------------------

/// 连接语音传输所需的会话信息。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VoiceConnectRequest {
    pub session_id: String,
    pub session_title: Option<String>,
    pub transcript_tail: String,
}

/// 发往 Live 数据通道的客户端事件；传输层负责附加 `event_id`。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VoiceClientEvent {
    Mute,
    Unmute,
    ResponseCreate,
    SessionUpdate { instructions: String },
    FunctionCallOutput { call_id: String, output: String },
    CommentaryAppend { content: String },
}

/// 语音传输接口：真实 WebRTC 与媒体设备尚未接入，由传输层实现后交给
/// [`super::screen::VoiceScreen`] 的执行方使用。
pub trait VoiceTransport {
    /// 打开传输并完成加入；驱动层负责超时并派发 `connect.succeeded` / `connect.failed` / `connect.timeout`。
    fn join(&mut self, request: &VoiceConnectRequest) -> Result<(), VoiceFailureReason>;
    /// 向数据通道发送客户端事件。
    fn send(&mut self, event: VoiceClientEvent) -> Result<(), VoiceFailureReason>;
    /// 静音或取消静音：同步切换音轨并发送对应客户端事件。
    fn mute(&mut self, muted: bool) -> Result<(), VoiceFailureReason>;
    /// 发送委派者指令（`session.update`）。
    fn instructions(&mut self, instructions: &str) -> Result<(), VoiceFailureReason>;
    /// 关闭传输；应可重复调用。
    fn close(&mut self);
}

// ---------------------------------------------------------------------------
// 语音闸门（gates.ts）
// ---------------------------------------------------------------------------

/// 改编自 voice-lab 的 QuietGate。用户说话从不受插话上限约束；
/// 挂起的结果只能在五秒后打断智能体。
#[derive(Clone, Debug)]
pub struct VoiceGates {
    user_at: f64,
    assistant_at: f64,
    user_speaking: bool,
    assistant_speaking: bool,
    answer_at: f64,
    answer_started: bool,
    held_at: Option<f64>,
}

impl Default for VoiceGates {
    fn default() -> Self {
        Self {
            user_at: f64::NEG_INFINITY,
            assistant_at: f64::NEG_INFINITY,
            user_speaking: false,
            assistant_speaking: false,
            answer_at: f64::NEG_INFINITY,
            answer_started: false,
            held_at: None,
        }
    }
}

impl VoiceGates {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn user(&mut self, speaking: bool, now: i64) {
        if speaking || self.user_speaking {
            self.user_at = now as f64;
        }
        self.user_speaking = speaking;
    }

    pub fn assistant(&mut self, speaking: bool, now: i64) {
        if speaking || self.assistant_speaking {
            self.assistant_at = now as f64;
        }
        self.assistant_speaking = speaking;
        if speaking && now as f64 - self.answer_at < 1200.0 {
            self.answer_started = true;
        }
    }

    pub fn answer(&mut self, now: i64) {
        self.answer_at = now as f64;
        self.answer_started = false;
    }

    pub fn released(&mut self) {
        self.held_at = None;
    }

    /// 距离允许播报还需等待的毫秒数；0 表示现在可以播报。
    pub fn delay(&mut self, now: i64) -> i64 {
        let now = now as f64;
        let held = *self.held_at.get_or_insert(now);
        if self.user_speaking {
            return 900;
        }
        let user = (if self.user_at > self.assistant_at {
            1500.0
        } else {
            900.0
        }) - (now - self.user_at);
        if user > 0.0 {
            return user as i64;
        }
        let answer = (if self.answer_started {
            15_000.0
        } else {
            1200.0
        }) - (now - self.answer_at);
        if answer > 0.0 && (!self.answer_started || self.assistant_speaking) {
            return answer as i64;
        }
        if now - held >= 5000.0 {
            return 0;
        }
        let wait = if self.assistant_speaking {
            900.0
        } else {
            900.0 - (now - self.assistant_at)
        };
        wait.max(0.0) as i64
    }
}

// ---------------------------------------------------------------------------
// 转录尾部（tail.ts）
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
struct Utterance {
    id: u64,
    role: VoiceSpeaker,
    text: String,
    at: i64,
    version: u64,
    sent: u64,
}

/// Live 发送的是转录增量而非定稿消息。相邻增量合并为一条话语，委派期间保留其版本。
#[derive(Clone, Debug, Default)]
pub struct TranscriptTail {
    entries: Vec<Utterance>,
    next: u64,
    reservations: BTreeMap<String, BTreeMap<u64, u64>>,
}

impl TranscriptTail {
    pub fn new() -> Self {
        Self::default()
    }

    /// 追加一段转录增量，返回所属话语的完整文本。
    pub fn append(&mut self, role: VoiceSpeaker, delta: &str, now: i64) -> String {
        if let Some(previous) = self.entries.last_mut() {
            if previous.role == role && now - previous.at < 1500 {
                previous.text.push_str(delta);
                previous.at = now;
                previous.version += 1;
                return previous.text.clone();
            }
        }
        let id = self.next;
        self.next += 1;
        self.entries.push(Utterance {
            id,
            role,
            text: delta.to_string(),
            at: now,
            version: 1,
            sent: 0,
        });
        if self.entries.len() > 60 {
            let excess = self.entries.len() - 60;
            self.entries.drain(0..excess);
        }
        delta.to_string()
    }

    /// 自上次委派以来双方的台词，对应 iOS 应用的 `transcript_delta`。
    pub fn capture(&mut self, id: &str) -> Vec<String> {
        let reserved_versions: BTreeMap<u64, u64> = {
            let mut merged: BTreeMap<u64, u64> = BTreeMap::new();
            for reservation in self.reservations.values() {
                for (entry_id, version) in reservation {
                    let slot = merged.entry(*entry_id).or_insert(0);
                    *slot = (*slot).max(*version);
                }
            }
            merged
        };
        let pending: Vec<&Utterance> = self
            .entries
            .iter()
            .filter(|entry| {
                let reserved = reserved_versions.get(&entry.id).copied().unwrap_or(0);
                entry.version > entry.sent.max(reserved)
            })
            .collect();
        let versions: BTreeMap<u64, u64> = pending
            .iter()
            .map(|entry| (entry.id, entry.version))
            .collect();
        self.reservations.insert(id.to_string(), versions);
        pending
            .iter()
            .map(|entry| {
                let suffix = if entry.sent > 0 {
                    " (updated utterance)"
                } else {
                    ""
                };
                format!("{}{suffix}: {}", entry.role.role(), entry.text.trim())
            })
            .collect()
    }

    /// 确认这次委派已收到这些台词。
    pub fn accept(&mut self, id: &str) {
        let versions = self.reservations.remove(id);
        for entry in &mut self.entries {
            let version = versions
                .as_ref()
                .and_then(|table| table.get(&entry.id).copied())
                .unwrap_or(0);
            entry.sent = entry.sent.max(version);
        }
    }

    /// 放弃这次委派的预留，台词会被下次委派再次带上。
    pub fn release(&mut self, id: &str) {
        self.reservations.remove(id);
    }

    /// 最近 12 条台词，最多保留末尾 2000 个字符。
    pub fn lines(&self) -> String {
        let joined = self
            .entries
            .iter()
            .rev()
            .take(12)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .map(|entry| format!("{}: {}", entry.role.role(), entry.text))
            .collect::<Vec<_>>()
            .join("\n");
        let count = joined.chars().count();
        if count <= 2000 {
            joined
        } else {
            joined.chars().skip(count - 2000).collect()
        }
    }

    /// 最新一条话语的编号；只有 `append` 开启新话语时才会变化。
    pub fn latest(&self) -> Option<u64> {
        self.entries.last().map(|entry| entry.id)
    }
}

// ---------------------------------------------------------------------------
// 会话与模型搜索（search.ts）
// ---------------------------------------------------------------------------

const FILLER: [&str; 23] = [
    "a",
    "an",
    "the",
    "my",
    "our",
    "that",
    "this",
    "one",
    "ones",
    "session",
    "sessions",
    "about",
    "for",
    "on",
    "in",
    "of",
    "to",
    "and",
    "with",
    "chat",
    "conversation",
    "called",
    "named",
];

/// 口述标题的会话搜索：名称可能带口头填充词、顺序任意，甚至听错了一两个字母。
#[derive(Clone, Debug)]
pub struct SessionSearch {
    pub phrase: String,
    pub terms: Vec<String>,
}

impl SessionSearch {
    pub fn new(query: &str) -> Self {
        let phrase = normalize(query);
        let words: Vec<String> = phrase
            .split(' ')
            .filter(|word| !word.is_empty())
            .map(str::to_string)
            .collect();
        let meaningful: Vec<String> = words
            .iter()
            .filter(|word| !FILLER.contains(&word.as_str()))
            .cloned()
            .collect();
        let terms = if meaningful.is_empty() {
            words
        } else {
            meaningful
        };
        Self { phrase, terms }
    }

    /// 最具体的词；整句匹配不到任何标题时用于第二次服务端搜索。
    pub fn longest_term(&self) -> Option<&str> {
        let mut longest: Option<&str> = None;
        for term in &self.terms {
            if longest.is_none_or(|current| term.chars().count() > current.chars().count()) {
                longest = Some(term.as_str());
            }
        }
        longest
    }

    /// 会话不匹配时返回 None；分数越高越相关。
    pub fn score(&self, title: Option<&str>, directory: &str) -> Option<i32> {
        if self.terms.is_empty() {
            return None;
        }
        let title = normalize(title.unwrap_or(""));
        // 有意义的词连起来也可当作整句：“the hex session” 精确指向 HEX。
        let named = self.terms.join(" ");
        if title == self.phrase || title == named {
            return Some(100);
        }
        if title.contains(&self.phrase) || title.contains(&named) {
            return Some(80);
        }
        let haystack = format!("{} {}", title, normalize(folder(directory)));
        let words: Vec<&str> = haystack
            .split(' ')
            .filter(|word| !word.is_empty())
            .collect();
        let joined = words.concat();
        let matched = self
            .terms
            .iter()
            .filter(|term| {
                let length = term.chars().count();
                words.iter().any(|word| {
                    word.starts_with(term.as_str()) || (length >= 5 && within_one_edit(word, term))
                }) || (length >= 4 && joined.contains(term.as_str()))
            })
            .count();
        if matched == self.terms.len() {
            return Some(50 + matched as i32 * 5);
        }
        if matched > 0 && matched * 2 >= self.terms.len() {
            return Some(20 + matched as i32 * 5);
        }
        None
    }
}

/// 匹配口述查询的模型：命中的词越多越靠前，每个词匹配名称或 ID 中一个词的开头。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VoiceModel {
    pub id: String,
    pub name: String,
    pub provider_id: String,
}

pub fn match_models(models: &[VoiceModel], query: Option<&str>) -> Vec<VoiceModel> {
    let terms = model_words(query.unwrap_or(""));
    if terms.is_empty() {
        return models.to_vec();
    }
    let mut ranked: Vec<(usize, i32, &VoiceModel)> = models
        .iter()
        .enumerate()
        .filter_map(|(index, model)| {
            let haystack = model_words(&format!(
                "{} {}/{}",
                model.name, model.provider_id, model.id
            ));
            let hits = terms
                .iter()
                .filter(|term| haystack.iter().any(|word| word.starts_with(term.as_str())))
                .count();
            if hits > 0 {
                Some((index, hits as i32, model))
            } else {
                None
            }
        })
        .collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    ranked
        .into_iter()
        .map(|(_, _, model)| model.clone())
        .collect()
}

pub fn folder(directory: &str) -> &str {
    directory
        .split('/')
        .filter(|part| !part.is_empty())
        .next_back()
        .unwrap_or(directory)
}

fn is_letter_or_number(ch: char) -> bool {
    ch.is_alphanumeric()
}

fn normalize(text: &str) -> String {
    let mut output = String::new();
    let mut pending_space = false;
    for original in text.chars() {
        for lowered in original.to_lowercase() {
            let folded = fold_diacritic(lowered);
            if is_letter_or_number(folded) {
                if pending_space && !output.is_empty() {
                    output.push(' ');
                }
                pending_space = false;
                output.push(folded);
            } else {
                pending_space = true;
            }
        }
    }
    output
}

/// 简化版去重音：标准库没有 NFD，覆盖常见拉丁重音字母保证口语搜索的容错。
fn fold_diacritic(ch: char) -> char {
    match ch {
        'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' | 'ā' => 'a',
        'ç' => 'c',
        'é' | 'è' | 'ê' | 'ë' | 'ē' => 'e',
        'í' | 'ì' | 'î' | 'ï' | 'ī' => 'i',
        'ñ' => 'n',
        'ó' | 'ò' | 'ô' | 'ö' | 'õ' | 'ø' | 'ō' => 'o',
        'ú' | 'ù' | 'û' | 'ü' | 'ū' => 'u',
        'ý' | 'ÿ' => 'y',
        'ž' => 'z',
        'š' => 's',
        'č' => 'c',
        'ł' => 'l',
        'đ' => 'd',
        other => other,
    }
}

// 保留版本里的点（“5.5”），让 “gpt 5.5” 不会通过单独的 “5” 也匹配 GPT-5.4。
fn model_words(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|ch: char| !(is_letter_or_number(ch) || ch == '.'))
        .map(|word| word.trim_matches('.'))
        .filter(|word| !word.is_empty())
        .map(str::to_string)
        .collect()
}

/// 判断两个词是否至多相差一次插入、删除或替换。
pub fn within_one_edit(a: &str, b: &str) -> bool {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    if a.len().abs_diff(b.len()) > 1 {
        return false;
    }
    let mut i = 0;
    let mut j = 0;
    let mut edits = 0;
    while i < a.len() && j < b.len() {
        if a[i] == b[j] {
            i += 1;
            j += 1;
            continue;
        }
        edits += 1;
        if edits > 1 {
            return false;
        }
        if a.len() >= b.len() {
            i += 1;
        }
        if a.len() <= b.len() {
            j += 1;
        }
    }
    edits + (a.len() - i) + (b.len() - j) <= 1
}

// ---------------------------------------------------------------------------
// 回复观察（replies.ts）与消息摘录（messages.ts）
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SentPrompt {
    pub session_id: String,
    pub prompt_id: String,
    pub title: String,
    pub instruction: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VoiceReply {
    pub session_id: String,
    pub prompt_id: String,
    pub title: String,
    pub instruction: String,
    pub message_id: String,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HeardReply {
    pub session_id: String,
    pub message_id: String,
}

/// 观察已发送语音提示对应的会话历史，找出可以朗读的回复。
#[derive(Clone, Debug, Default)]
pub struct ReplyWatch {
    prompts: Vec<SentPrompt>,
    delivered: BTreeSet<String>,
}

impl ReplyWatch {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn sent(&mut self, prompt: SentPrompt) {
        if let Some(existing) = self
            .prompts
            .iter_mut()
            .find(|item| item.prompt_id == prompt.prompt_id)
        {
            *existing = prompt;
        } else {
            self.prompts.push(prompt);
        }
    }

    pub fn sessions(&self) -> Vec<String> {
        let mut ordered = Vec::new();
        for prompt in &self.prompts {
            if !ordered.contains(&prompt.session_id) {
                ordered.push(prompt.session_id.clone());
            }
        }
        ordered
    }

    pub fn pending(&self, session_id: &str) -> Vec<String> {
        self.prompts
            .iter()
            .filter(|prompt| prompt.session_id == session_id)
            .map(|prompt| prompt.prompt_id.clone())
            .collect()
    }

    pub fn heard(&mut self, session_id: &str, message_ids: &[String]) {
        for id in message_ids {
            self.delivered.insert(format!("{session_id}:{id}"));
        }
    }

    /// 历史按交付顺序排列，而不是按准入 ID 顺序。只有空闲边界才结算回复；
    /// 后来的用户请求绝不能把自己的回答送给更早的语音提示。
    pub fn reconcile(&self, session_id: &str, messages: &[WatchMessage]) -> Vec<VoiceReply> {
        let mut state_prompt: Option<SentPrompt> = None;
        let mut state_reply: Option<VoiceReply> = None;
        let mut replies = Vec::new();
        for message in messages {
            match message.kind {
                WatchMessageKind::User | WatchMessageKind::Synthetic => {
                    state_prompt = self
                        .prompts
                        .iter()
                        .find(|prompt| {
                            prompt.prompt_id == message.id && prompt.session_id == session_id
                        })
                        .cloned();
                    state_reply = None;
                }
                WatchMessageKind::Assistant => {
                    if let Some(prompt) = &state_prompt {
                        if message.completed && !message.error {
                            let text = message.text.trim();
                            if !text.is_empty() {
                                state_reply = Some(VoiceReply {
                                    session_id: prompt.session_id.clone(),
                                    prompt_id: prompt.prompt_id.clone(),
                                    title: prompt.title.clone(),
                                    instruction: prompt.instruction.clone(),
                                    message_id: message.id.clone(),
                                    text: text.to_string(),
                                });
                            }
                        }
                    }
                }
                WatchMessageKind::Idle => {
                    if let Some(reply) = &state_reply {
                        if message.succeeded
                            && !self
                                .delivered
                                .contains(&format!("{session_id}:{}", reply.message_id))
                        {
                            replies.push(reply.clone());
                        }
                    }
                    state_prompt = None;
                    state_reply = None;
                }
                WatchMessageKind::Other => {}
            }
        }
        replies
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WatchMessageKind {
    User,
    Synthetic,
    Assistant,
    Idle,
    Other,
}

/// 供 `ReplyWatch` 与 `message_excerpts` 使用的消息视图。
/// `text`：用户/合成消息取消息文本，助手消息取文本部分按换行拼接的结果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WatchMessage {
    pub id: String,
    pub kind: WatchMessageKind,
    pub text: String,
    /// 助手消息的 `time.completed`。
    pub completed: bool,
    /// 助手消息的错误标记。
    pub error: bool,
    /// 空闲事件的 `outcome == "succeeded"`。
    pub succeeded: bool,
}

impl WatchMessage {
    pub fn entry(id: impl Into<String>, kind: WatchMessageKind, text: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            kind,
            text: text.into(),
            completed: false,
            error: false,
            succeeded: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MessageExcerpt {
    pub id: String,
    pub role: String,
    pub text: String,
}

/// 只保留对话文本，用于响应历史预览；推理、附件与工具输出都不进入。
pub fn message_excerpts(messages: &[WatchMessage]) -> Vec<MessageExcerpt> {
    messages
        .iter()
        .filter_map(|message| {
            let role = match message.kind {
                WatchMessageKind::Assistant => "assistant",
                WatchMessageKind::User => "user",
                WatchMessageKind::Synthetic => "synthetic",
                WatchMessageKind::Idle | WatchMessageKind::Other => return None,
            };
            Some(MessageExcerpt {
                id: message.id.clone(),
                role: role.to_string(),
                text: message.text.chars().take(400).collect(),
            })
        })
        .collect()
}

// ---------------------------------------------------------------------------
// 委派交接文档（handoff.ts）
// ---------------------------------------------------------------------------

pub const HANDOFF_HEADER: &str = "Voice delegation. The user is on a voice call with a voice agent, which hands their requests to you. Instruction is the user's own spoken words since the previous delegation, transcribed from speech, so it may contain recognition errors and disfluencies: resolve meaning from the complete utterance, not a disfluent prefix. Voice, when present, is how the voice agent framed the request. Transcript delta is the surrounding voice conversation, both sides, for context, not additional commands. Lead your reply with one or two plain sentences suitable for reading aloud, then any detail; answer only what was asked, with no unrequested tips. If this arrives while you are already working (a follow-up, nudge, or status check), answer it promptly: a clear status update, the finished result if you have enough, or the precise blocker or input you need; then continue on the fastest safe path.";

pub const HANDOFF_CONTINUED_HEADER: &str = "Voice delegation (continued). Same fields as before.";

/// 会话超过这段时间没有委派时，再次附上完整头部。
pub const HANDOFF_HEADER_LAPSE: i64 = 30 * 60 * 1000;

/// 把委派交接文档格式化为 iOS 应用相同字段顺序的 JSON。
pub fn format_handoff(
    instruction: &str,
    transcript: &[String],
    context: Option<&str>,
    full: bool,
) -> String {
    let header = if full {
        HANDOFF_HEADER
    } else {
        HANDOFF_CONTINUED_HEADER
    };
    let mut lines = vec!["{".to_string()];
    if let Some(context) = context.map(str::trim).filter(|value| !value.is_empty()) {
        lines.push(format!(
            "  \"context\": {},",
            serde_json::to_string(context).unwrap_or_else(|_| "\"\"".to_string())
        ));
    }
    lines.push(format!(
        "  \"instruction\": {},",
        serde_json::to_string(instruction).unwrap_or_else(|_| "\"\"".to_string())
    ));
    if transcript.is_empty() {
        lines.push("  \"transcript_delta\": []".to_string());
    } else {
        lines.push("  \"transcript_delta\": [".to_string());
        for (index, line) in transcript.iter().enumerate() {
            let comma = if index + 1 < transcript.len() {
                ","
            } else {
                ""
            };
            lines.push(format!(
                "    {}{comma}",
                serde_json::to_string(line).unwrap_or_else(|_| "\"\"".to_string())
            ));
        }
        lines.push("  ]".to_string());
    }
    lines.push("}".to_string());
    format!("{header}\n{}", lines.join("\n"))
}
