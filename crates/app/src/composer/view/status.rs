// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 输入区底部状态行与三段弹层：会话统计、Token 用量与上下文窗口预算。
//!
//! 对应 Electron `packages/app/src/session/composer/session-status.tsx`：
//! 状态行静默显示轮次/步骤、token 总量与缓存命中、上下文占比，
//! 每一段点击后在按钮上方弹出对应明细卡片。

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    Anchor, AnchoredPositionMode, AnyElement, App, Bounds, ClickEvent, Div, MouseButton,
    MouseDownEvent, Pixels, Point, Window, anchored, canvas, deferred, div, point, prelude::*,
    px, relative,
};

use protocol::model::TokenUsage;
use theme::Theme;
use ui::icons::Icon;
use ui::widgets;

use crate::composer::model::{
    ComposerStatusView, ContextStatusView, StatusPromptChars,
};

/// 当前展开的状态弹层。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatusPanel {
    Stats,
    Usage,
    Context,
}

/// 三个状态按钮在窗口中的命中区域，用于区分点击按钮与点击外部。
#[derive(Clone, Copy, Debug, Default)]
pub struct StatusHitAreas {
    stats: Option<Bounds<Pixels>>,
    usage: Option<Bounds<Pixels>>,
    context: Option<Bounds<Pixels>>,
}

impl StatusHitAreas {
    fn clear(&mut self) {
        self.stats = None;
        self.usage = None;
        self.context = None;
    }

    fn set(&mut self, panel: StatusPanel, bounds: Bounds<Pixels>) {
        match panel {
            StatusPanel::Stats => self.stats = Some(bounds),
            StatusPanel::Usage => self.usage = Some(bounds),
            StatusPanel::Context => self.context = Some(bounds),
        }
    }

    pub fn contains(&self, point: &Point<Pixels>) -> bool {
        [self.stats, self.usage, self.context]
            .into_iter()
            .flatten()
            .any(|bounds| bounds.contains(point))
    }
}

/// 状态行三段是否至少有一段可展示。
pub fn has_any(status: &ComposerStatusView) -> bool {
    stats_visible(status) || usage_visible(status) || context_visible(status)
}

pub fn panel_available(status: &ComposerStatusView, panel: StatusPanel) -> bool {
    match panel {
        StatusPanel::Stats => stats_visible(status),
        StatusPanel::Usage => usage_visible(status),
        StatusPanel::Context => context_visible(status),
    }
}

fn stats_visible(status: &ComposerStatusView) -> bool {
    status.stats.turns != 0 || status.stats.steps != 0
}

fn usage_visible(status: &ComposerStatusView) -> bool {
    status.tokens.total() > 0
}

fn context_visible(status: &ComposerStatusView) -> bool {
    status.context.is_some()
}

/// 渲染输入卡片下方的固定高度状态行。
pub fn render(
    theme: &Theme,
    status: &ComposerStatusView,
    open: Option<StatusPanel>,
    hit_areas: Rc<RefCell<StatusHitAreas>>,
    on_toggle: impl Fn(StatusPanel, &ClickEvent, &mut Window, &mut App) + Clone + 'static,
    on_dismiss: impl Fn(&MouseDownEvent, &mut Window, &mut App) + Clone + 'static,
) -> Div {
    // 每次重绘先清空命中区域，避免本帧隐藏的按钮残留上一帧的位置。
    hit_areas.borrow_mut().clear();
    let mut row = div()
        .mt(px(2.))
        .h(px(24.))
        .w_full()
        .flex()
        .items_center()
        .justify_center()
        .gap(px(8.))
        .overflow_hidden()
        .text_size(px(12.))
        .line_height(px(18.))
        .text_color(theme.colors.text_muted);
    if !has_any(status) {
        return row;
    }
    if stats_visible(status) {
        let label = stats_label(status);
        let panel = (open == Some(StatusPanel::Stats))
            .then(|| status_panel(stats_card(theme, status), on_dismiss.clone()));
        row = row.child(status_entry(
            theme,
            "composer-status-stats",
            StatusPanel::Stats,
            Icon::Gauge.view(14., theme.colors.text_muted).into_any_element(),
            label,
            open == Some(StatusPanel::Stats),
            panel,
            hit_areas.clone(),
            {
                let on_toggle = on_toggle.clone();
                move |event, window, cx| on_toggle(StatusPanel::Stats, event, window, cx)
            },
        ));
    }
    if usage_visible(status) {
        let label = usage_label(status);
        let panel = (open == Some(StatusPanel::Usage))
            .then(|| status_panel(usage_card(theme, status), on_dismiss.clone()));
        row = row.child(status_entry(
            theme,
            "composer-status-usage",
            StatusPanel::Usage,
            Icon::Database
                .view(14., theme.colors.text_muted)
                .into_any_element(),
            label,
            open == Some(StatusPanel::Usage),
            panel,
            hit_areas.clone(),
            {
                let on_toggle = on_toggle.clone();
                move |event, window, cx| on_toggle(StatusPanel::Usage, event, window, cx)
            },
        ));
    }
    if let Some(context) = status.context.as_ref() {
        let label = format!("{}%", context.percent);
        let icon = widgets::progress_ring(
            14.,
            context.percent,
            theme.colors.send_bg,
            theme.colors.icon_primary,
        )
        .into_any_element();
        let panel = (open == Some(StatusPanel::Context))
            .then(|| status_panel(context_card(theme, context), on_dismiss.clone()));
        row = row.child(status_entry(
            theme,
            "composer-status-context",
            StatusPanel::Context,
            icon,
            label,
            open == Some(StatusPanel::Context),
            panel,
            hit_areas.clone(),
            move |event, window, cx| on_toggle(StatusPanel::Context, event, window, cx),
        ));
    }
    row
}

fn status_entry(
    theme: &Theme,
    id: &'static str,
    panel_kind: StatusPanel,
    icon: AnyElement,
    label: String,
    open: bool,
    panel: Option<AnyElement>,
    hit_areas: Rc<RefCell<StatusHitAreas>>,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Div {
    let button = div()
        .id(id)
        .relative()
        .h(px(24.))
        .min_w(px(0.))
        .px(px(6.))
        .flex()
        .items_center()
        .gap(px(6.))
        .rounded(px(999.))
        .cursor_pointer()
        .whitespace_nowrap()
        .when(open, |el| {
            el.bg(theme.colors.overlay_hover)
                .text_color(theme.colors.text_base)
        })
        .when(!open, |el| {
            el.hover(|style| {
                style
                    .bg(theme.colors.overlay_hover)
                    .text_color(theme.colors.text_secondary)
            })
        })
        .child(
            canvas(
                move |bounds, _, _| hit_areas.borrow_mut().set(panel_kind, bounds),
                |_, _, _, _| {},
            )
            .absolute()
            .size_full(),
        )
        .on_click(on_click)
        .child(icon)
        .child(div().truncate().child(label));

    div()
        .relative()
        .flex()
        .items_start()
        .child(button)
        .when_some(panel, |el, panel| {
            el.child(
                deferred(
                    anchored()
                        .anchor(Anchor::BottomLeft)
                        .offset(point(px(0.), px(-8.)))
                        .position_mode(AnchoredPositionMode::Local)
                        .snap_to_window_with_margin(px(8.))
                        .child(panel),
                )
                .with_priority(1),
            )
        })
}

/// 让卡片自身拦截鼠标并吞掉卡片内的按下，避免穿透编辑器抢焦点。
fn status_panel(
    content: AnyElement,
    on_dismiss: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    div()
        .id("composer-status-card")
        .occlude()
        .on_mouse_down_out(move |event, window, cx| on_dismiss(event, window, cx))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
        .child(content)
        .into_any_element()
}

fn card(theme: &Theme) -> Div {
    widgets::surface(theme)
        .w(px(248.))
        .p(px(4.))
        .flex()
        .flex_col()
}

fn card_head(theme: &Theme, title: &str, value: String) -> Div {
    div()
        .min_h(px(26.))
        .px(px(8.))
        .flex()
        .items_center()
        .gap(px(12.))
        .text_size(px(12.))
        .line_height(px(18.))
        .text_color(theme.colors.text_base)
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .font_weight(gpui::FontWeight::MEDIUM)
                .child(title.to_owned()),
        )
        .child(div().flex_shrink_0().child(value))
}

fn card_separator(theme: &Theme) -> Div {
    div()
        .h(px(0.5))
        .mx(px(4.))
        .my(px(2.))
        .bg(theme.colors.border_muted)
}

fn card_row(theme: &Theme, label: &str, value: String) -> Div {
    div()
        .min_h(px(24.))
        .px(px(8.))
        .flex()
        .items_center()
        .gap(px(12.))
        .text_size(px(12.))
        .line_height(px(18.))
        .text_color(theme.colors.text_muted)
        .child(div().truncate().child(label.to_owned()))
        .child(
            div()
                .ml_auto()
                .flex_shrink_0()
                .text_color(theme.colors.text_base)
                .child(value),
        )
}

fn stats_label(status: &ComposerStatusView) -> String {
    let stats = &status.stats;
    let mut label = format!("{} 轮 {} 步", stats.turns, stats.steps);
    if let Some(rate) = stats_rate(stats) {
        label.push_str(&format!(" · {} tok/s", format_number(rate)));
    }
    label
}

fn stats_rate(stats: &protocol::session::SessionStats) -> Option<f64> {
    (stats.model_time > 0 && stats.output_tokens > 0).then(|| {
        stats.output_tokens as f64 / stats.model_time as f64 * 1000.0
    })
}

fn stats_card(theme: &Theme, status: &ComposerStatusView) -> AnyElement {
    let stats = &status.stats;
    let rate = stats_rate(stats)
        .map(format_number)
        .map(|rate| format!("{rate} tok/s"))
        .unwrap_or_else(|| "—".to_owned());
    card(theme)
        .child(card_head(
            theme,
            "会话统计",
            format!("{} 轮 {} 步", stats.turns, stats.steps),
        ))
        .child(card_separator(theme))
        .child(card_row(
            theme,
            "模型用时",
            format_duration(stats.model_time),
        ))
        .child(card_row(
            theme,
            "工具调用用时",
            format_duration(stats.tool_time),
        ))
        .child(card_row(theme, "输出速度 (TPS)", rate))
        .into_any_element()
}

fn cache_hit_percent(tokens: &TokenUsage) -> u64 {
    let prompt = tokens.prompt_tokens();
    if prompt == 0 {
        return 0;
    }
    ((tokens.cache_read_tokens as f64 / prompt as f64) * 100.0).round() as u64
}

fn usage_label(status: &ComposerStatusView) -> String {
    format!(
        "{} tok · 缓存命中 {}%",
        format_compact(status.tokens.total()),
        cache_hit_percent(&status.tokens)
    )
}

fn usage_card(theme: &Theme, status: &ComposerStatusView) -> AnyElement {
    let tokens = &status.tokens;
    let total = tokens.total();
    let cache_hit = cache_hit_percent(tokens);
    let mut body = card(theme)
        .child(card_head(
            theme,
            "Token 用量",
            format!("{} tok", format_int(total)),
        ))
        .child(card_separator(theme))
        .child(card_row(theme, "缓存命中", format!("{cache_hit}%")))
        .child(card_row(
            theme,
            "未缓存输入",
            format!("{} tok", format_int(tokens.input_tokens)),
        ))
        .child(card_row(
            theme,
            "缓存读取",
            format!("{} tok", format_int(tokens.cache_read_tokens)),
        ));
    if tokens.cache_write_tokens > 0 {
        body = body.child(card_row(
            theme,
            "缓存写入",
            format!("{} tok", format_int(tokens.cache_write_tokens)),
        ));
    }
    body.child(card_row(
        theme,
        "输出",
        format!("{} tok", format_int(tokens.output_total())),
    ))
    .into_any_element()
}

fn context_card(theme: &Theme, context: &ContextStatusView) -> AnyElement {
    let (system_tokens, history_tokens, tool_tokens) =
        composition(context.split, context.used);
    let parts = [
        ("系统提示词", system_tokens, theme.colors.chart_system),
        ("对话历史", history_tokens, theme.colors.chart_history),
        ("工具结果", tool_tokens, theme.colors.chart_tools),
        ("输出预留", context.output, theme.colors.chart_output),
        ("安全余量", context.safety, theme.colors.chart_safety),
    ];
    let percents = percentages(&parts.iter().map(|(_, tokens, _)| *tokens).collect::<Vec<_>>(), context.limit);
    let track = div()
        .flex()
        .gap(px(2.))
        .h(px(8.))
        .mt(px(8.))
        .mb(px(4.))
        .overflow_hidden()
        .rounded(px(999.))
        .children(parts.iter().map(|(_, tokens, color)| {
            let share = if context.limit > 0 {
                (*tokens as f32 / context.limit as f32).clamp(0., 1.)
            } else {
                0.
            };
            div().h_full().w(relative(share)).bg(*color)
        }));
    let rows = div()
        .flex()
        .flex_col()
        .children(parts.iter().enumerate().map(|(index, (label, _, color))| {
            div()
                .min_h(px(24.))
                .flex()
                .items_center()
                .gap(px(8.))
                .text_size(px(12.))
                .line_height(px(18.))
                .text_color(theme.colors.text_muted)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(
                            div()
                                .size(px(7.))
                                .flex_shrink_0()
                                .rounded(px(999.))
                                .bg(*color),
                        )
                        .child((*label).to_owned()),
                )
                .child(
                    div()
                        .ml_auto()
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(theme.colors.text_base)
                        .child(format!("{}%", percents[index])),
                )
        }));
    card(theme)
        .child(
            div()
                .p(px(8.))
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .text_size(px(12.))
                        .line_height(px(18.))
                        .text_color(theme.colors.text_muted)
                        .child("上下文窗口")
                        .child(
                            div()
                                .ml_auto()
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(theme.colors.text_base)
                                .child(format!(
                                    "{} tokens",
                                    format_int(context.limit)
                                )),
                        ),
                )
                .child(track)
                .child(rows),
        )
        .into_any_element()
}

/// 提示词按字符占比分配到实测提示词 token；余数归工具结果。
fn composition(split: StatusPromptChars, prompt: u64) -> (u64, u64, u64) {
    let total = split
        .system
        .saturating_add(split.history)
        .saturating_add(split.tool_results);
    if total == 0 {
        return (prompt, 0, 0);
    }
    let system = (((split.system as f64 / total as f64) * prompt as f64).round() as u64)
        .min(prompt);
    let history =
        (((split.history as f64 / total as f64) * prompt as f64).round() as u64)
            .min(prompt.saturating_sub(system));
    let tool = prompt.saturating_sub(system).saturating_sub(history);
    (system, history, tool)
}

/// 把各部分占比四舍五入到整数百分比，并由最大项补足 100% 漂移。
fn percentages(tokens: &[u64], limit: u64) -> Vec<u32> {
    let mut values: Vec<u32> = tokens
        .iter()
        .map(|tokens| {
            if limit > 0 {
                ((*tokens as f64 / limit as f64) * 100.0).round() as u32
            } else {
                0
            }
        })
        .collect();
    let sum: i64 = values.iter().map(|value| *value as i64).sum();
    let drift = 100 - sum;
    if drift != 0 {
        let max = tokens.iter().copied().max().unwrap_or(0);
        if let Some(index) = tokens.iter().position(|tokens| *tokens == max) {
            let adjusted = (values[index] as i64 + drift).max(0) as u32;
            values[index] = adjusted;
        }
    }
    values
}

fn format_int(value: u64) -> String {
    let digits = value.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, ch) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

fn format_compact(value: u64) -> String {
    if value < 10_000 {
        return format_int(value);
    }
    if value < 100_000_000 {
        return format!("{}万", format_number(value as f64 / 10_000.0));
    }
    format!("{}亿", format_number(value as f64 / 100_000_000.0))
}

fn format_number(value: f64) -> String {
    let rounded = (value * 10.0).round() / 10.0;
    if (rounded - rounded.trunc()).abs() < 0.001 {
        return format!("{}", rounded.trunc() as i64);
    }
    format!("{rounded:.1}")
}

fn format_duration(milliseconds: u64) -> String {
    let seconds = (milliseconds as f64 / 100.0).round() / 10.0;
    if seconds < 60.0 {
        return format!("{} 秒", format_number(seconds));
    }
    let whole = (milliseconds as f64 / 1000.0).round() as u64;
    let minutes = whole / 60;
    if minutes < 60 {
        return format!("{} 分 {} 秒", minutes, whole % 60);
    }
    format!("{} 小时 {} 分", minutes / 60, minutes % 60)
}
