// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 输入区模型选择卡片：推理强度主页与模型列表页。
//!
//! 对应 Electron `ComposerModelControl`、`model-card.css` 与 `overlay.css`：
//! 卡片宽 264px、圆角 12px，各尺寸按默认界面字号设计并随界面字号等比缩放，
//! 浮层材质复用 `ui::widgets::composer_overlay`；主页含变体标签、当前模型行
//! 与滑块，列表页含返回按钮、搜索框与按供应商分组的模型行。视图只接收借用
//! 数据与回调，状态与滚动句柄由调用方保存。

use std::ops::Range;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    Animation, AnimationExt, AnyElement, App, ClickEvent, Div, ElementInputHandler, Entity,
    FocusHandle, FontWeight, KeyDownEvent, MouseDownEvent, ScrollHandle, SharedString, Stateful,
    StyledText, Window, canvas, div, prelude::*, px,
};

use theme::{Theme, ui_rem};
use ui::icons::Icon;
use ui::widgets::{self, SliderDrag, SliderEvent};

use crate::composer::Screen;

/// 主页当前展示的模型：供应商显示名与模型名。
pub struct CurrentModelView<'a> {
    pub provider: Option<&'a str>,
    pub name: &'a str,
}

/// 推理强度滑块的视图数据。
pub struct VariantView {
    /// 当前变体标签，已按首字母大写展示。
    pub label: String,
    /// 档位总数，至少为 1。
    pub options: usize,
    pub selected: usize,
    pub drag: Option<SliderDrag>,
}

/// 主页视图。
pub struct ModelMainView<'a> {
    pub current: CurrentModelView<'a>,
    pub variant: VariantView,
}

/// 列表页的一条模型行。
pub struct ModelRowView<'a> {
    /// 模型在 `Controls::models` 中的下标，选中时回传。
    pub option_index: usize,
    pub name: &'a str,
    pub selected: bool,
    pub active: bool,
}

/// 列表页的一个供应商分组。
pub struct ModelGroupView<'a> {
    pub provider_name: String,
    pub rows: Vec<ModelRowView<'a>>,
}

/// 列表页视图。
pub struct ModelListView<'a> {
    /// 当前模型是否带变体，决定是否显示返回主页的按钮。
    pub has_variants: bool,
    pub query: &'a str,
    /// 搜索词中输入法组合范围的字符范围。
    pub marked: Option<Range<usize>>,
    pub groups: Vec<ModelGroupView<'a>>,
    pub empty_label: &'a str,
}

/// 卡片当前页内容。
pub enum ModelCardContent<'a> {
    Main(ModelMainView<'a>),
    Models(ModelListView<'a>),
}

/// 卡片交互回调，由调用方打包状态更新逻辑。
pub struct ModelCardHandlers {
    pub on_variant: Rc<dyn Fn(SliderEvent, &mut Window, &mut App)>,
    pub on_open_models: Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>,
    pub on_back: Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>,
    pub on_search_key: Rc<dyn Fn(&KeyDownEvent, &mut Window, &mut App)>,
    pub on_clear_search: Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>,
    pub on_select: Rc<dyn Fn(usize, &ClickEvent, &mut Window, &mut App)>,
    pub on_out: Rc<dyn Fn(&MouseDownEvent, &mut Window, &mut App)>,
}

/// 面板高度上限：与 Electron `model-card.css` 一致，取 400px 与窗口高度减 180px
/// 的较小者；列表页按内容自适应高度，超过上限时在内部滚动。
const MAX_HEIGHT: f32 = 400.;
const VIEWPORT_RESERVED: f32 = 180.;
/// 面板宽度与圆角，对齐 Electron `model-card.css`。
const PANEL_WIDTH: f32 = 264.;
const PANEL_RADIUS: f32 = 12.;
/// 列表页各区块高度，用于计算内容自适应高度。
const HEADER_HEIGHT: f32 = 32.;
const SEARCH_HEIGHT: f32 = 28.;
const SEARCH_PADDING_Y: f32 = 12.;
const GROUP_HEADER_HEIGHT: f32 = 28.;
const ROW_HEIGHT: f32 = 28.;
const GROUP_GAP: f32 = 10.;
const LIST_PADDING_BOTTOM: f32 = 8.;
const EMPTY_HEIGHT: f32 = 60.;
/// 弹出动画：`popover-v2-in` 150ms `cubic-bezier(0.22, 1, 0.36, 1)`，
/// 上移 4px 并淡入。
const POPUP_DURATION_MS: u64 = 150;
const POPUP_RISE: f32 = 4.;

/// 渲染模型选择卡片；`serial` 每次打开递增，让弹出动画重新播放。
pub fn render(
    theme: &Theme,
    window: &Window,
    content: ModelCardContent<'_>,
    serial: usize,
    scroll: &ScrollHandle,
    search_focus: &FocusHandle,
    input_view: Entity<Screen>,
    handlers: ModelCardHandlers,
) -> AnyElement {
    let typography = &theme.typography;
    let max_height = (window.viewport_size().height.as_f32()
        - typography.ui_px(VIEWPORT_RESERVED))
    .clamp(0., typography.ui_px(MAX_HEIGHT));
    let panel = widgets::composer_overlay(theme, "composer-model-card")
        .flex()
        .flex_col()
        .w(px(typography.ui_px(PANEL_WIDTH)))
        .rounded(px(typography.ui_px(PANEL_RADIUS)))
        .overflow_hidden()
        .max_h(px(max_height));
    let panel = match content {
        ModelCardContent::Main(view) => panel.child(main_page(theme, &view, &handlers)),
        ModelCardContent::Models(view) => {
            let height = models_height(theme, &view).min(max_height);
            panel.h(px(height)).child(models_page(
                theme,
                &view,
                scroll,
                search_focus,
                input_view,
                &handlers,
            ))
        }
    };
    let on_out = handlers.on_out.clone();
    let rise = typography.ui_px(POPUP_RISE);

    panel
        .on_mouse_down_out(move |event, window, cx| on_out(event, window, cx))
        .with_animation(
            ("composer-model-card", serial),
            Animation::new(Duration::from_millis(POPUP_DURATION_MS))
                .with_easing(popup_easing),
            move |el, progress| {
                let progress = progress.clamp(0., 1.);
                el.opacity(progress)
                    .mt(px(rise * (1. - progress)))
            },
        )
        .into_any_element()
}

/// 列表页内容高度：头部、搜索区与各分组按默认字号下的固定行高累加，
/// 再随界面字号缩放，与 Electron 通过 ResizeObserver 得到的自适应高度一致。
fn models_height(theme: &Theme, view: &ModelListView<'_>) -> f32 {
    let mut list = LIST_PADDING_BOTTOM;
    if view.groups.is_empty() {
        list += EMPTY_HEIGHT;
    } else {
        for (index, group) in view.groups.iter().enumerate() {
            if index > 0 {
                list += GROUP_GAP;
            }
            list += GROUP_HEADER_HEIGHT;
            list += group.rows.len() as f32 * ROW_HEIGHT;
            // 分组内头部与各行之间 1px 间距。
            list += group.rows.len() as f32;
        }
    }
    theme
        .typography
        .ui_px(HEADER_HEIGHT + SEARCH_PADDING_Y + SEARCH_HEIGHT + list)
}

/// CSS `cubic-bezier(0.22, 1, 0.36, 1)`：起步快、收尾平滑的弹出曲线。
fn popup_easing(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    let (mut low, mut high) = (0., 1.);
    let mut u = t;
    for _ in 0..24 {
        let x = cubic_bezier(u, 0.22, 0.36);
        if (x - t).abs() < 1e-5 {
            break;
        }
        if x < t {
            low = u;
        } else {
            high = u;
        }
        u = (low + high) / 2.;
    }
    cubic_bezier(u, 1., 1.)
}

fn cubic_bezier(u: f32, p1: f32, p2: f32) -> f32 {
    let inv = 1. - u;
    3. * inv * inv * u * p1 + 3. * inv * u * u * p2 + u * u * u
}

fn main_page(theme: &Theme, view: &ModelMainView<'_>, handlers: &ModelCardHandlers) -> Div {
    let colors = theme.colors;
    let scaled = |value: f32| px(theme.typography.ui_px(value));
    let mut line = div()
        .min_w(px(0.))
        .flex_1()
        .flex()
        .items_center()
        .justify_center()
        .overflow_hidden()
        .whitespace_nowrap()
        .text_size(ui_rem(13.))
        .line_height(ui_rem(20.));
    if let Some(provider) = view.current.provider {
        line = line
            .child(
                div()
                    .flex_shrink_0()
                    .text_color(colors.text_muted)
                    .child(provider.to_owned()),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .mx(scaled(6.))
                    .text_color(colors.icon_faint)
                    .child("/"),
            );
    }
    line = line.child(
        div()
            .min_w(px(0.))
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .text_color(colors.text_base)
            .child(view.current.name.to_owned()),
    );

    let on_open = handlers.on_open_models.clone();
    let current_row = div()
        .id("composer-model-current-row")
        .w_full()
        .h(scaled(28.))
        .px(scaled(6.))
        .flex()
        .items_center()
        .gap(scaled(8.))
        .rounded(scaled(8.))
        .cursor_pointer()
        .text_size(ui_rem(13.))
        .line_height(ui_rem(20.))
        .hover(|style| style.bg(colors.overlay_hover))
        .on_click(move |event, window, cx| on_open(event, window, cx))
        // 左侧留出与右侧箭头等宽的占位，让模型名在整行居中。
        .child(div().w(scaled(14.)).flex_shrink_0())
        .child(line)
        .child(
            div()
                .flex_shrink_0()
                .child(
                    Icon::NewChevronRight.view(theme.typography.ui_px(16.), colors.text_muted),
                ),
        );

    let variant = &view.variant;
    let on_variant = handlers.on_variant.clone();
    let slider = widgets::slider(
        theme,
        "composer-variant-slider",
        variant.options,
        variant.selected,
        variant.drag,
        move |event, window, cx| on_variant(event, window, cx),
    );

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(scaled(12.))
        .p(scaled(12.))
        .child(
            div()
                .w_full()
                .text_center()
                .text_size(ui_rem(13.))
                .line_height(ui_rem(20.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(colors.text_accent)
                .child(variant.label.clone()),
        )
        .child(current_row)
        .child(slider)
}

fn models_page(
    theme: &Theme,
    view: &ModelListView<'_>,
    scroll: &ScrollHandle,
    search_focus: &FocusHandle,
    input_view: Entity<Screen>,
    handlers: &ModelCardHandlers,
) -> Div {
    div()
        .w_full()
        .flex()
        .flex_col()
        .flex_1()
        .min_h(px(0.))
        .child(list_header(theme, view.has_variants, handlers))
        .child(search_field(
            theme,
            view.query,
            view.marked.clone(),
            search_focus,
            input_view,
            handlers,
        ))
        .child(model_list(theme, view, scroll, handlers))
}

fn list_header(theme: &Theme, has_variants: bool, handlers: &ModelCardHandlers) -> Div {
    let colors = theme.colors;
    let scaled = |value: f32| px(theme.typography.ui_px(value));
    let mut header = div()
        .h(scaled(32.))
        .flex_shrink_0()
        .flex()
        .items_center()
        .gap(scaled(4.))
        .px(scaled(6.));
    if has_variants {
        let on_back = handlers.on_back.clone();
        header = header.child(
            div()
                .id("composer-model-back")
                .size(scaled(24.))
                .flex_shrink_0()
                .rounded(scaled(8.))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|style| style.bg(colors.overlay_hover))
                .on_click(move |event, window, cx| on_back(event, window, cx))
                .child(
                    Icon::NewOutlineArrowLeft
                        .view(theme.typography.ui_px(16.), colors.text_muted),
                ),
        );
    }
    header.child(
        div()
            .min_w(px(0.))
            .flex_1()
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .text_size(ui_rem(13.))
            .line_height(ui_rem(20.))
            .text_color(colors.text_secondary)
            .child("选择模型"),
    )
}

fn search_field(
    theme: &Theme,
    query: &str,
    marked: Option<Range<usize>>,
    search_focus: &FocusHandle,
    input_view: Entity<Screen>,
    handlers: &ModelCardHandlers,
) -> Div {
    let colors = theme.colors;
    let scaled = |value: f32| px(theme.typography.ui_px(value));
    let empty = query.is_empty();
    let text = if empty { "搜索模型" } else { query };
    let marked = marked
        .filter(|_| !empty)
        .and_then(|range| widgets::char_range_bytes(query, range));
    let focus_for_click = search_focus.clone();
    let focus_for_input = search_focus.clone();
    let on_key = handlers.on_search_key.clone();
    let input_layer = super::editor::input_layer(
        canvas(
            |_, _, _| {},
            move |bounds, _, window, cx| {
                window.handle_input(
                    &focus_for_input,
                    ElementInputHandler::new(bounds, input_view.clone()),
                    cx,
                );
            },
        )
        .size_full(),
    );
    let mut field = div()
        .id("composer-model-search")
        .relative()
        .h(scaled(SEARCH_HEIGHT))
        .w_full()
        .flex()
        .items_center()
        .gap(scaled(8.))
        .px(scaled(8.))
        .rounded(scaled(12.))
        .bg(colors.main_bg)
        .shadow(theme.input_shadow())
        .text_size(ui_rem(14.))
        .line_height(ui_rem(20.))
        .text_color(if empty {
            colors.text_muted
        } else {
            colors.text_base
        })
        .cursor_text()
        .track_focus(search_focus)
        .on_key_down(move |event, window, cx| on_key(event, window, cx))
        .on_click(move |_, window, cx| {
            window.focus(&focus_for_click, cx);
        })
        .child(
            div()
                .min_w(px(0.))
                .flex_1()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(search_text(text, marked)),
        );
    if !empty {
        let on_clear = handlers.on_clear_search.clone();
        field = field.child(
            div()
                .id("composer-model-search-clear")
                .size(scaled(20.))
                .flex_shrink_0()
                .rounded(scaled(8.))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|style| style.bg(colors.overlay_hover))
                .on_click(move |event, window, cx| on_clear(event, window, cx))
                .child(Icon::XmarkSmall.view(theme.typography.ui_px(16.), colors.text_muted)),
        );
    }
    field = field.child(input_layer);

    div()
        .w_full()
        .flex_shrink_0()
        .pt(scaled(4.))
        .px(scaled(8.))
        .pb(scaled(8.))
        .child(field)
}

/// 搜索框文本；输入法组字时给组合范围加下划线。
fn search_text(text: &str, marked: Option<Range<usize>>) -> StyledText {
    let styled = StyledText::new(SharedString::from(text.to_owned()));
    match marked {
        Some(range) => styled.with_highlights([(range, widgets::marked_underline_highlight())]),
        None => styled,
    }
}

fn model_list(
    theme: &Theme,
    view: &ModelListView<'_>,
    scroll: &ScrollHandle,
    handlers: &ModelCardHandlers,
) -> Stateful<Div> {
    let scaled = |value: f32| px(theme.typography.ui_px(value));
    let mut list = div()
        .id("composer-model-scroll")
        .flex()
        .flex_col()
        .flex_1()
        .min_h(px(0.))
        .gap(scaled(GROUP_GAP))
        .overflow_y_scroll()
        .scrollbar_width(px(0.))
        .track_scroll(scroll)
        .px(scaled(8.))
        .pb(scaled(LIST_PADDING_BOTTOM));
    if view.groups.is_empty() {
        list = list.child(
            div()
                .w_full()
                .py(scaled(20.))
                .text_center()
                .text_size(ui_rem(13.))
                .line_height(ui_rem(20.))
                .text_color(theme.colors.text_secondary)
                .child(view.empty_label.to_owned()),
        );
    } else {
        for group in &view.groups {
            let mut section = div()
                .w_full()
                .flex()
                .flex_col()
                .gap(scaled(1.))
                .child(group_header(theme, group));
            for row in &group.rows {
                section = section.child(model_row(theme, row, handlers));
            }
            list = list.child(section);
        }
    }
    list
}

fn group_header(theme: &Theme, group: &ModelGroupView<'_>) -> Div {
    let colors = theme.colors;
    let scaled = |value: f32| px(theme.typography.ui_px(value));
    div()
        .w_full()
        .min_h(scaled(GROUP_HEADER_HEIGHT))
        .px(scaled(8.))
        .flex()
        .items_center()
        .gap(scaled(6.))
        .child(
            div()
                .min_w(px(0.))
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_size(ui_rem(12.))
                .line_height(ui_rem(18.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(colors.text_secondary)
                .child(group.provider_name.clone()),
        )
        .child(
            div()
                .flex_shrink_0()
                .text_size(ui_rem(11.))
                .line_height(ui_rem(16.))
                .text_color(colors.text_secondary)
                .child(group.rows.len().to_string()),
        )
}

fn model_row(theme: &Theme, row: &ModelRowView<'_>, handlers: &ModelCardHandlers) -> Stateful<Div> {
    let colors = theme.colors;
    let scaled = |value: f32| px(theme.typography.ui_px(value));
    let option_index = row.option_index;
    let on_select = handlers.on_select.clone();
    let highlighted = row.selected || row.active;
    div()
        .id(("composer-model-row", option_index))
        .w_full()
        .min_h(scaled(ROW_HEIGHT))
        .px(scaled(8.))
        .py(scaled(4.))
        .flex()
        .items_center()
        .gap(scaled(8.))
        .rounded(scaled(8.))
        .cursor_pointer()
        .when(highlighted, |el| el.bg(colors.overlay_hover))
        .hover(|style| style.bg(colors.overlay_hover))
        .on_click(move |event, window, cx| on_select(option_index, event, window, cx))
        .child(
            div()
                .w(scaled(16.))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .when(row.selected, |el| {
                    el.child(
                        Icon::NewCheck.view(theme.typography.ui_px(16.), colors.icon_primary),
                    )
                }),
        )
        .child(
            div()
                .min_w(px(0.))
                .flex_1()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_size(ui_rem(13.))
                .line_height(ui_rem(20.))
                .text_color(colors.text_base)
                .child(row.name.to_owned()),
        )
}
