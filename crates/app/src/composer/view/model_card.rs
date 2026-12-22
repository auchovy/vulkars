// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 输入区模型选择卡片：推理强度主页与模型列表页。
//!
//! 对应 Electron `ComposerModelControl` 与 `model-card.css`：卡片宽 264px、
//! 圆角 12px，主页含变体标签、当前模型行与滑块，列表页含返回按钮、搜索框
//! 与按供应商分组的模型行。视图只接收借用数据与回调，状态与滚动句柄由
//! 调用方保存。

use std::rc::Rc;
use std::time::Duration;

use gpui::{
    Animation, AnimationExt, AnyElement, App, ClickEvent, Div, ElementInputHandler, Entity,
    FocusHandle, FontWeight, KeyDownEvent, MouseButton, MouseDownEvent, ScrollHandle, Stateful,
    Window, canvas, div, ease_out_quint, prelude::*, px,
};

use theme::Theme;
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
/// 的较小者；列表页按此固定高度，内容超出时在内部滚动。
const MAX_HEIGHT: f32 = 400.;
const VIEWPORT_RESERVED: f32 = 180.;
/// 面板宽度与圆角，对齐 Electron `model-card.css`。
const PANEL_WIDTH: f32 = 264.;
const PANEL_RADIUS: f32 = 12.;
/// 弹出动画时长。
const POPUP_DURATION_MS: u64 = 160;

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
    let max_height =
        px((window.viewport_size().height.as_f32() - VIEWPORT_RESERVED).clamp(0., MAX_HEIGHT));
    let panel = widgets::surface(theme)
        .flex()
        .flex_col()
        .w(px(PANEL_WIDTH))
        .rounded(px(PANEL_RADIUS))
        .overflow_hidden()
        .max_h(max_height);
    let panel = match content {
        ModelCardContent::Main(view) => panel.child(main_page(theme, &view, &handlers)),
        ModelCardContent::Models(view) => panel
            .h(max_height)
            .child(models_page(
                theme,
                &view,
                scroll,
                search_focus,
                input_view,
                &handlers,
            )),
    };
    let on_out = handlers.on_out.clone();

    panel
        .id("composer-model-card")
        .occlude()
        .on_mouse_down_out(move |event, window, cx| on_out(event, window, cx))
        // 卡片盖在编辑器上方，面板自身的按下不能穿透去抢编辑器焦点。
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
        .with_animation(
            ("composer-model-card", serial),
            Animation::new(Duration::from_millis(POPUP_DURATION_MS)).with_easing(ease_out_quint()),
            |el, progress| el.opacity(progress),
        )
        .into_any_element()
}

fn main_page(theme: &Theme, view: &ModelMainView<'_>, handlers: &ModelCardHandlers) -> Div {
    let colors = theme.colors;
    let mut line = div()
        .min_w(px(0.))
        .flex_1()
        .flex()
        .items_center()
        .justify_center()
        .overflow_hidden()
        .whitespace_nowrap()
        .text_size(px(13.))
        .line_height(px(20.));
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
                    .mx(px(6.))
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
        .h(px(28.))
        .px(px(6.))
        .flex()
        .items_center()
        .gap(px(8.))
        .rounded(px(8.))
        .cursor_pointer()
        .text_size(px(13.))
        .line_height(px(20.))
        .hover(|style| style.bg(colors.overlay_hover))
        .on_click(move |event, window, cx| on_open(event, window, cx))
        // 左侧留出与右侧箭头等宽的占位，让模型名在整行居中。
        .child(div().w(px(14.)).flex_shrink_0())
        .child(line)
        .child(
            div()
                .flex_shrink_0()
                .child(Icon::NewChevronRight.view(16., colors.text_muted)),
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
        .gap(px(12.))
        .p(px(12.))
        .child(
            div()
                .w_full()
                .text_center()
                .text_size(px(13.))
                .line_height(px(20.))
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
        .child(search_field(theme, view.query, search_focus, input_view, handlers))
        .child(model_list(theme, view, scroll, handlers))
}

fn list_header(theme: &Theme, has_variants: bool, handlers: &ModelCardHandlers) -> Div {
    let colors = theme.colors;
    let mut header = div()
        .h(px(32.))
        .flex_shrink_0()
        .flex()
        .items_center()
        .gap(px(4.))
        .px(px(6.));
    if has_variants {
        let on_back = handlers.on_back.clone();
        header = header.child(
            div()
                .id("composer-model-back")
                .size(px(24.))
                .flex_shrink_0()
                .rounded(px(8.))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|style| style.bg(colors.overlay_hover))
                .on_click(move |event, window, cx| on_back(event, window, cx))
                .child(Icon::NewOutlineArrowLeft.view(16., colors.text_muted)),
        );
    }
    header.child(
        div()
            .min_w(px(0.))
            .flex_1()
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .text_size(px(13.))
            .line_height(px(20.))
            .text_color(colors.text_secondary)
            .child("选择模型"),
    )
}

fn search_field(
    theme: &Theme,
    query: &str,
    search_focus: &FocusHandle,
    input_view: Entity<Screen>,
    handlers: &ModelCardHandlers,
) -> Div {
    let colors = theme.colors;
    let empty = query.is_empty();
    let text = if empty { "搜索模型" } else { query };
    let focus_for_click = search_focus.clone();
    let focus_for_input = search_focus.clone();
    let on_key = handlers.on_search_key.clone();
    let input_layer = super::editor::input_layer(canvas(
        |_, _, _| {},
        move |bounds, _, window, cx| {
            window.handle_input(
                &focus_for_input,
                ElementInputHandler::new(bounds, input_view.clone()),
                cx,
            );
        },
    )
    .size_full());
    let mut field = div()
        .id("composer-model-search")
        .relative()
        .h(px(28.))
        .w_full()
        .flex()
        .items_center()
        .gap(px(8.))
        .px(px(8.))
        .rounded(px(12.))
        .bg(colors.main_bg)
        .shadow(theme.input_shadow())
        .text_size(px(14.))
        .line_height(px(20.))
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
                .child(text.to_owned()),
        );
    if !empty {
        let on_clear = handlers.on_clear_search.clone();
        field = field.child(
            div()
                .id("composer-model-search-clear")
                .size(px(20.))
                .flex_shrink_0()
                .rounded(px(8.))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|style| style.bg(colors.overlay_hover))
                .on_click(move |event, window, cx| on_clear(event, window, cx))
                .child(Icon::XmarkSmall.view(16., colors.text_muted)),
        );
    }
    field = field.child(input_layer);

    div()
        .w_full()
        .flex_shrink_0()
        .pt(px(4.))
        .px(px(8.))
        .pb(px(8.))
        .child(field)
}

fn model_list(
    theme: &Theme,
    view: &ModelListView<'_>,
    scroll: &ScrollHandle,
    handlers: &ModelCardHandlers,
) -> Stateful<Div> {
    let mut items = Vec::new();
    for (group_index, group) in view.groups.iter().enumerate() {
        items.push(group_header(theme, group, group_index > 0).into_any_element());
        for row in &group.rows {
            items.push(model_row(theme, row, handlers).into_any_element());
        }
    }
    let mut list = div()
        .id("composer-model-scroll")
        .flex()
        .flex_col()
        .flex_1()
        .min_h(px(0.))
        .gap(px(1.))
        .overflow_y_scroll()
        .track_scroll(scroll)
        .px(px(8.))
        .pb(px(8.));
    if items.is_empty() {
        list = list.child(
            div()
                .w_full()
                .py(px(20.))
                .text_center()
                .text_size(px(13.))
                .line_height(px(20.))
                .text_color(theme.colors.text_secondary)
                .child(view.empty_label.to_owned()),
        );
    } else {
        list = list.children(items);
    }
    list
}

fn group_header(theme: &Theme, group: &ModelGroupView<'_>, spaced: bool) -> Div {
    let colors = theme.colors;
    div()
        .w_full()
        .min_h(px(28.))
        .px(px(8.))
        .flex()
        .items_center()
        .gap(px(6.))
        .when(spaced, |el| el.mt(px(9.)))
        .child(
            div()
                .min_w(px(0.))
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_size(px(12.))
                .line_height(px(18.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(colors.text_secondary)
                .child(group.provider_name.clone()),
        )
        .child(
            div()
                .flex_shrink_0()
                .text_size(px(11.))
                .line_height(px(16.))
                .text_color(colors.text_secondary)
                .child(group.rows.len().to_string()),
        )
}

fn model_row(theme: &Theme, row: &ModelRowView<'_>, handlers: &ModelCardHandlers) -> Stateful<Div> {
    let colors = theme.colors;
    let option_index = row.option_index;
    let on_select = handlers.on_select.clone();
    let highlighted = row.selected || row.active;
    div()
        .id(("composer-model-row", option_index))
        .w_full()
        .h(px(28.))
        .px(px(8.))
        .flex()
        .items_center()
        .gap(px(8.))
        .rounded(px(8.))
        .cursor_pointer()
        .when(highlighted, |el| el.bg(colors.overlay_hover))
        .hover(|style| style.bg(colors.overlay_hover))
        .on_click(move |event, window, cx| on_select(option_index, event, window, cx))
        .child(
            div()
                .w(px(16.))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .when(row.selected, |el| {
                    el.child(Icon::NewCheck.view(16., colors.text_base))
                }),
        )
        .child(
            div()
                .min_w(px(0.))
                .flex_1()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_size(px(13.))
                .line_height(px(20.))
                .text_color(colors.text_base)
                .child(row.name.to_owned()),
        )
}
