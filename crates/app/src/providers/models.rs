// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 模型可见性、最近使用、收藏、变体、搜索与代理规则（对应 `packages/app/src/providers/models/*`）。

use std::collections::{HashMap, HashSet};

use gpui::{App, Context, FocusHandle, IntoElement, KeyDownEvent, Render, Window};

use crate::providers::view::models::{ModelAction, ModelListView, ModelRowView};
use theme::Theme;

use super::catalog::{
    ModelInfo, ModelKey, demo_models, is_free_model, latest_models, unique_models,
};

pub const RECENT_LIMIT: usize = 5;

/// luxon 的六个月窗口（平均月长度 30.436875 天），保持与旧前端一致的毫秒数。
pub const SIX_MONTHS_MS: i64 = 15_778_476_000;

pub fn model_key(key: &ModelKey) -> String {
    key.key()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Visibility {
    Show,
    Hide,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelVisibilityEntry {
    pub provider_id: String,
    pub model_id: String,
    pub visibility: Visibility,
}

/// `YYYY-MM-DD` 与 ISO 时间转 epoch 毫秒；无法解析返回 None（对应 `Date.parse` 的 NaN）。
pub fn parse_release_date_ms(value: &str) -> Option<i64> {
    let date = value.trim();
    let bytes = date.as_bytes();

    if bytes.len() < 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }

    let year = date.get(0..4)?.parse::<i64>().ok()?;
    let month = date.get(5..7)?.parse::<i64>().ok()?;
    let day = date.get(8..10)?.parse::<i64>().ok()?;

    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }

    let mut millis = days_from_civil(year, month, day) * 86_400_000;

    if bytes.len() > 10 {
        let time = date.get(11..)?.trim_end_matches('Z');
        let parts = time.split(':').collect::<Vec<_>>();

        if parts.len() < 2 {
            return None;
        }

        let hour = parts[0].parse::<i64>().ok()?;
        let minute = parts[1].parse::<i64>().ok()?;
        let second_part = parts.get(2).copied().unwrap_or("0");
        let second = second_part
            .split('+')
            .next()
            .and_then(|part| part.split('-').next())
            .unwrap_or(second_part)
            .parse::<f64>()
            .ok()?;

        if !(0..=23).contains(&hour)
            || !(0..=59).contains(&minute)
            || !(0.0..=60.0).contains(&second)
        {
            return None;
        }

        millis += hour * 3_600_000 + minute * 60_000 + (second * 1000.0) as i64;
    }

    Some(millis)
}

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let yoe = year - era * 400;
    let month_prime = if month > 2 { month - 3 } else { month + 9 };
    let doy = (153 * month_prime + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

pub fn is_recent_release(release_ms: i64, now_ms: i64) -> bool {
    (now_ms - release_ms).abs() < SIX_MONTHS_MS
}

/// 最近窗口内各家族的最新模型 key 集合。
pub fn recent_latest_keys(models: &[ModelInfo], now_ms: i64) -> Vec<ModelKey> {
    let recent = models
        .iter()
        .filter(|model| {
            parse_release_date_ms(&model.release_date)
                .map(|released| is_recent_release(released, now_ms))
                .unwrap_or(false)
        })
        .cloned()
        .collect::<Vec<_>>();

    latest_models(&recent)
}

pub fn free_model_keys(models: &[ModelInfo]) -> Vec<ModelKey> {
    models
        .iter()
        .filter(|model| is_free_model(model, &model.provider_id))
        .map(|model| ModelKey::new(model.provider_id.clone(), model.id.clone()))
        .collect()
}

#[derive(Clone, Debug, Default)]
pub struct ModelsState {
    pub user: Vec<ModelVisibilityEntry>,
    pub recent: Vec<ModelKey>,
    pub favorite: Vec<ModelKey>,
    pub variant: HashMap<String, String>,
}

impl ModelsState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn visibility(&self, model: &ModelKey) -> Option<Visibility> {
        self.user
            .iter()
            .rev()
            .find(|entry| {
                entry.provider_id == model.provider_id && entry.model_id == model.model_id
            })
            .map(|entry| entry.visibility)
    }

    pub fn set_visibility(&mut self, model: &ModelKey, visible: bool) {
        let state = if visible {
            Visibility::Show
        } else {
            Visibility::Hide
        };

        if let Some(entry) = self.user.iter_mut().find(|entry| {
            entry.provider_id == model.provider_id && entry.model_id == model.model_id
        }) {
            entry.visibility = state;
            return;
        }

        self.user.push(ModelVisibilityEntry {
            provider_id: model.provider_id.clone(),
            model_id: model.model_id.clone(),
            visibility: state,
        });
    }

    /// 将模型放入最近列表顶部，去重并截断到 `RECENT_LIMIT`。
    pub fn push_recent(&mut self, model: ModelKey) {
        let mut next = unique_models(
            &[model]
                .into_iter()
                .chain(self.recent.iter().cloned())
                .collect::<Vec<_>>(),
        );
        next.truncate(RECENT_LIMIT);
        self.recent = next;
    }

    /// 最新收藏排在最前；已在收藏中则移除。
    pub fn toggle_favorite(&mut self, model: &ModelKey) {
        let before = self.favorite.len();
        self.favorite.retain(|item| {
            item.provider_id != model.provider_id || item.model_id != model.model_id
        });

        if self.favorite.len() == before {
            self.favorite.insert(0, model.clone());
        }
    }

    pub fn is_favorite(&self, model: &ModelKey) -> bool {
        self.favorite
            .iter()
            .any(|item| item.provider_id == model.provider_id && item.model_id == model.model_id)
    }

    pub fn get_variant(&self, model: &ModelKey) -> Option<&str> {
        self.variant.get(&model.variant_key()).map(String::as_str)
    }

    pub fn set_variant(&mut self, model: &ModelKey, value: Option<&str>) {
        self.variant
            .insert(model.variant_key(), value.unwrap_or("default").to_string());
    }

    pub fn visible(
        &self,
        model: &ModelKey,
        latest: &HashSet<String>,
        free: &HashSet<String>,
        release_parsed: bool,
    ) -> bool {
        match self.visibility(model) {
            Some(Visibility::Hide) => false,
            Some(Visibility::Show) => true,
            None => {
                let key = model.key();
                latest.contains(&key) || free.contains(&key) || !release_parsed
            }
        }
    }
}

/// 模型选择列表：搜索、可见性、收藏与变体交互。
pub struct ModelList {
    models: Vec<ModelInfo>,
    state: ModelsState,
    query: String,
    selected: Option<ModelKey>,
    search_focus: FocusHandle,
    now_ms: i64,
}

impl ModelList {
    pub fn new(cx: &mut Context<Self>, models: Vec<ModelInfo>) -> Self {
        Self {
            models,
            state: ModelsState::new(),
            query: String::new(),
            selected: None,
            search_focus: cx.focus_handle(),
            now_ms: now_millis(),
        }
    }

    pub fn demo(cx: &mut Context<Self>) -> Self {
        Self::new(cx, demo_models())
    }

    pub fn selected(&self) -> Option<&ModelKey> {
        self.selected.as_ref()
    }

    pub fn visible_entries(&self) -> Vec<ModelInfo> {
        let latest = recent_latest_keys(&self.models, self.now_ms)
            .into_iter()
            .map(|key| key.key())
            .collect::<HashSet<_>>();
        let free = free_model_keys(&self.models)
            .into_iter()
            .map(|key| key.key())
            .collect::<HashSet<_>>();

        self.models
            .iter()
            .filter(|model| {
                let key = ModelKey::new(model.provider_id.clone(), model.id.clone());
                let parsed = parse_release_date_ms(&model.release_date).is_some();
                self.state.visible(&key, &latest, &free, parsed)
            })
            .filter(|model| {
                let fields = [
                    model.name.as_str(),
                    model.id.as_str(),
                    model.provider_id.as_str(),
                ];
                matches_model_search(&self.query, &fields)
            })
            .cloned()
            .collect()
    }

    fn toggle_favorite(&mut self, key: ModelKey, cx: &mut Context<Self>) {
        self.state.toggle_favorite(&key);
        cx.notify();
    }

    fn select(&mut self, key: ModelKey, cx: &mut Context<Self>) {
        self.state.push_recent(key.clone());
        self.selected = Some(key);
        cx.notify();
    }

    fn cycle_variant(&mut self, model: &ModelInfo, cx: &mut Context<Self>) {
        let key = ModelKey::new(model.provider_id.clone(), model.id.clone());
        let configured = self.state.get_variant(&key);
        let input = VariantInput {
            variants: model.variants.clone(),
            selected: None,
            configured: configured.map(str::to_string),
            preferred: None,
        };
        let next = cycle_model_variant(&input);
        self.state.set_variant(&key, next.as_deref());
        cx.notify();
    }
}

impl ModelList {
    fn handle_action(&mut self, action: ModelAction, cx: &mut Context<Self>) {
        match action {
            ModelAction::Select(index) => {
                if let Some(model) = self.visible_entries().into_iter().nth(index) {
                    let key = ModelKey::new(model.provider_id.clone(), model.id.clone());
                    self.select(key, cx);
                }
            }
            ModelAction::ToggleFavorite(index) => {
                if let Some(model) = self.visible_entries().into_iter().nth(index) {
                    let key = ModelKey::new(model.provider_id.clone(), model.id.clone());
                    self.toggle_favorite(key, cx);
                }
            }
            ModelAction::CycleVariant(index) => {
                if let Some(model) = self.visible_entries().into_iter().nth(index) {
                    self.cycle_variant(&model, cx);
                }
            }
        }
    }

    fn on_search_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let key = event.keystroke.key.to_lowercase();

        if key == "backspace" {
            if self.query.pop().is_some() {
                cx.notify();
            }
            return;
        }

        if key == "escape" {
            if !self.query.is_empty() {
                self.query.clear();
                cx.notify();
            }
            return;
        }

        if let Some(ch) = event.keystroke.key_char.as_deref() {
            if !ch.is_empty() && !ch.chars().any(|c| c.is_control()) {
                self.query.push_str(ch);
                cx.notify();
            }
        }
    }
}

struct ModelRowProjection {
    key: String,
    display_name: String,
    provider_id: String,
    selected: bool,
    favorite: bool,
    variant: Option<String>,
    has_variants: bool,
}

impl Render for ModelList {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::from_appearance(window.appearance());
        let entries = self.visible_entries();
        let rows: Vec<ModelRowProjection> = entries
            .iter()
            .map(|model| {
                let key = ModelKey::new(model.provider_id.clone(), model.id.clone());
                let variant = self
                    .state
                    .get_variant(&key)
                    .map(str::to_string)
                    .or_else(|| {
                        let input = VariantInput {
                            variants: model.variants.clone(),
                            selected: None,
                            configured: None,
                            preferred: None,
                        };
                        resolve_model_variant(&input)
                    });
                ModelRowProjection {
                    key: key.key(),
                    display_name: display_model_name(&model.name),
                    provider_id: model.provider_id.clone(),
                    selected: self.selected.as_ref() == Some(&key),
                    favorite: self.state.is_favorite(&key),
                    variant,
                    has_variants: !model.variants.is_empty(),
                }
            })
            .collect();
        let row_views: Vec<ModelRowView<'_>> = rows
            .iter()
            .map(|row| ModelRowView {
                key: &row.key,
                display_name: &row.display_name,
                provider_id: &row.provider_id,
                selected: row.selected,
                favorite: row.favorite,
                variant: row.variant.as_deref(),
                has_variants: row.has_variants,
            })
            .collect();
        let view = ModelListView {
            query: &self.query,
            focus: &self.search_focus,
            rows: &row_views,
        };

        let weak = cx.weak_entity();
        let on_action = move |action: ModelAction, _window: &mut Window, cx: &mut App| {
            let _ = weak.update(cx, |list, cx| list.handle_action(action, cx));
        };
        let weak = cx.weak_entity();
        let on_search_key = move |event: &KeyDownEvent, _window: &mut Window, cx: &mut App| {
            let _ = weak.update(cx, |list, cx| list.on_search_key(event, cx));
        };

        crate::providers::view::models::render(&theme, &view, on_action, on_search_key)
    }
}

fn now_millis() -> i64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

pub fn display_model_name(name: &str) -> String {
    name.replace("(latest)", "").trim().to_string()
}

pub fn is_latest_name(name: &str) -> bool {
    name.contains("(latest)")
}

// ---------------------------------------------------------------------------
// 变体
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentModel {
    pub provider_id: String,
    pub model_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentInfo {
    pub model: Option<AgentModel>,
    pub variant: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VariantModel {
    pub provider_id: String,
    pub model_id: String,
    pub variants: Option<Vec<String>>,
}

/// 代理配置的变体只对同一模型生效，并要求模型本身声明了变体。
pub fn get_configured_agent_variant(
    agent: Option<&AgentInfo>,
    model: Option<&VariantModel>,
) -> Option<String> {
    let agent = agent?;
    let variant = agent.variant.as_ref()?;
    let agent_model = agent.model.as_ref()?;
    let model = model?;

    if model.variants.is_none() {
        return None;
    }

    if agent_model.provider_id != model.provider_id || agent_model.model_id != model.model_id {
        return None;
    }

    Some(variant.clone())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SelectedVariant {
    /// TS 中的 `null`：显式选择默认，覆盖保存值或配置。
    Default,
    Value(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VariantInput {
    pub variants: Vec<String>,
    /// `None` 表示 TS 的 `undefined`（未选择）；`Some(Default)` 表示 `null`。
    pub selected: Option<SelectedVariant>,
    pub configured: Option<String>,
    pub preferred: Option<String>,
}

pub fn resolve_model_variant(input: &VariantInput) -> Option<String> {
    if input.selected == Some(SelectedVariant::Default) {
        return None;
    }

    let value = match &input.selected {
        Some(SelectedVariant::Value(value)) => Some(value.as_str()),
        Some(SelectedVariant::Default) => unreachable!(),
        None => input.preferred.as_deref().or(input.configured.as_deref()),
    }?;

    if value.is_empty() || value == "default" {
        return None;
    }

    input
        .variants
        .iter()
        .any(|variant| variant == value)
        .then(|| value.to_string())
}

pub fn cycle_model_variant(input: &VariantInput) -> Option<String> {
    match resolve_model_variant(input) {
        Some(current) => input
            .variants
            .iter()
            .position(|variant| *variant == current)
            .and_then(|index| input.variants.get(index + 1))
            .cloned(),
        None => input.variants.first().cloned(),
    }
}

// ---------------------------------------------------------------------------
// 搜索
// ---------------------------------------------------------------------------

pub fn normalize_model_search(value: &str) -> String {
    value
        .to_lowercase()
        .chars()
        .map(|ch| if ch.is_alphanumeric() { ch } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn compact_model_search(value: &str) -> String {
    normalize_model_search(value).replace(' ', "")
}

pub fn matches_model_search(query: &str, values: &[&str]) -> bool {
    let search = normalize_model_search(query);

    if search.is_empty() {
        return true;
    }

    let compact = compact_model_search(query);

    values.iter().any(|value| {
        normalize_model_search(value).contains(&search)
            || compact_model_search(value).contains(&compact)
    })
}

// ---------------------------------------------------------------------------
// 代理
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentEntry {
    pub name: String,
    pub native: Option<bool>,
}

pub fn has_custom_agent(items: &[AgentEntry]) -> bool {
    items.iter().any(|item| item.native == Some(false))
}

/// 优先命中请求的代理，其次 `build`，最后第一项。
pub fn resolve_agent<'a>(items: &'a [AgentEntry], name: Option<&str>) -> Option<&'a AgentEntry> {
    items
        .iter()
        .find(|item| Some(item.name.as_str()) == name)
        .or_else(|| items.iter().find(|item| item.name == "build"))
        .or_else(|| items.first())
}

// ---------------------------------------------------------------------------
// 配置中的模型
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfiguredModel {
    pub provider_id: String,
    pub model_id: String,
    pub variant: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConfiguredModelValue {
    Text(String),
    Object {
        provider_id: String,
        model: String,
        variant: Option<String>,
    },
}

/// 配置里的 `"provider/model"` 或对象值，解析为模型选择。
pub fn parse_configured_model(value: Option<ConfiguredModelValue>) -> Option<ConfiguredModel> {
    match value? {
        ConfiguredModelValue::Text(text) => {
            let mut parts = text.split('/');
            let provider_id = parts.next()?.to_string();
            let rest = parts.collect::<Vec<_>>().join("/");

            if provider_id.is_empty() || rest.is_empty() {
                return None;
            }

            Some(ConfiguredModel {
                provider_id,
                model_id: rest,
                variant: None,
            })
        }
        ConfiguredModelValue::Object {
            provider_id,
            model,
            variant,
        } => Some(ConfiguredModel {
            provider_id,
            model_id: model,
            variant,
        }),
    }
}
