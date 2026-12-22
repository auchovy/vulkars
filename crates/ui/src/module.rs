// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 融合模块页公共组件：收件箱、定时任务、探索、知识库共用的单栏布局、
//! 页头、分组标题、卡片外壳、空态与操作按钮。
//!
//! 取值对应 Electron `packages/app/src/shell/module-page.css` 与
//! `module-page.tsx`：内容区居中 900px（探索 1180px）、页头动作右对齐、
//! 分组标题带计数与细分隔线、卡片 12px 圆角加 0.5px 内描边。

use gpui::{
    AnyElement, App, BoxShadow, ClickEvent, Div, ElementId, FocusHandle, FontWeight, KeyDownEvent,
    Rgba, SharedString, Stateful, Window, div, prelude::*, px,
};

use crate::icons::Icon;
use crate::theme::Theme;

/// 常规内容列最大宽度（--module-page max-width）。
pub const READING_MAX_WIDTH: f32 = 900.;
/// 目录型内容列最大宽度（探索页）。
pub const WIDE_MAX_WIDTH: f32 = 1180.;

/// 融合页滚动容器：单栏滚动，内容居中并按 4px 节奏留白。
pub fn page(id: impl Into<ElementId>, wide: bool, children: Vec<AnyElement>) -> Stateful<Div> {
    let max_width = if wide {
        WIDE_MAX_WIDTH
    } else {
        READING_MAX_WIDTH
    };
    div()
        .id(id)
        .flex_1()
        .min_h(px(0.))
        .w_full()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .items_center()
        .child(
            div()
                .w_full()
                .max_w(px(max_width))
                .flex()
                .flex_col()
                .gap(px(20.))
                .px(px(24.))
                .pt(px(32.))
                .pb(px(64.))
                .children(children),
        )
}

/// 页头：20px 粗体标题（可带 13px 计数）、一行描述与右侧动作区。
pub fn header(
    theme: &Theme,
    title: impl Into<SharedString>,
    count: Option<String>,
    description: Option<&str>,
    actions: Vec<AnyElement>,
) -> Div {
    let title: SharedString = title.into();
    let mut heading = div().flex().items_baseline().gap(px(6.)).child(
        div()
            .text_size(px(20.))
            .line_height(px(28.))
            .font_weight(FontWeight::BOLD)
            .text_color(theme.colors.text_base)
            .child(title),
    );
    if let Some(count) = count {
        heading = heading.child(
            div()
                .text_size(px(13.))
                .line_height(px(20.))
                .text_color(theme.colors.text_muted)
                .child(count),
        );
    }

    let mut text = div()
        .flex_1()
        .min_w(px(0.))
        .flex()
        .flex_col()
        .child(heading);
    if let Some(description) = description {
        text = text.child(
            div()
                .mt(px(8.))
                .text_size(px(13.))
                .line_height(px(20.))
                .text_color(theme.colors.text_secondary)
                .child(description.to_owned()),
        );
    }

    div()
        .flex()
        .items_start()
        .gap(px(16.))
        .child(text)
        .when(!actions.is_empty(), |el| {
            el.child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .pt(px(2.))
                    .children(actions),
            )
        })
}

/// 宽页页头（探索市场）：30px 粗体标题、14px 描述与紧凑右侧动作区。
/// 对应 Electron `explore.css` 的 `.explore-market-head`。
pub fn wide_header(
    theme: &Theme,
    title: impl Into<SharedString>,
    description: Option<&str>,
    actions: Vec<AnyElement>,
) -> Div {
    let title: SharedString = title.into();
    let mut text = div().flex_1().min_w(px(0.)).flex().flex_col().child(
        div()
            .text_size(px(30.))
            .line_height(px(28.))
            .font_weight(FontWeight::BOLD)
            .text_color(theme.colors.text_base)
            .child(title),
    );
    if let Some(description) = description {
        text = text.child(
            div()
                .mt(px(8.))
                .text_size(px(14.))
                .line_height(px(20.))
                .text_color(theme.colors.text_muted)
                .child(description.to_owned()),
        );
    }

    div()
        .flex()
        .items_start()
        .gap(px(24.))
        .child(text)
        .when(!actions.is_empty(), |el| {
            el.child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .pt(px(2.))
                    .children(actions),
            )
        })
}

/// 宽页分组标题（探索市场）：16px 粗体标题与贯穿内容列的细分隔线。
/// 对应 Electron `explore.css` 的 `.explore-market-group-head`。
pub fn wide_group_header(theme: &Theme, title: &str) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(12.))
        .child(
            div()
                .flex_none()
                .text_size(px(16.))
                .line_height(px(24.))
                .font_weight(FontWeight::BOLD)
                .text_color(theme.colors.text_base)
                .child(title.to_owned()),
        )
        .child(div().h(px(1.)).flex_1().bg(theme.colors.border_muted))
}

/// 分组容器：分组标题与卡片之间 16px 间距。
pub fn group(children: Vec<AnyElement>) -> Div {
    div().flex().flex_col().gap(px(16.)).children(children)
}

/// 分组标题：12px medium 标题 + 可选计数 + 细分隔线，可折叠时左侧带箭头。
pub fn group_header(
    theme: &Theme,
    id: impl Into<ElementId>,
    title: &str,
    count: Option<usize>,
    expanded: Option<bool>,
    on_toggle: Option<Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>>,
) -> Div {
    let label = div().flex().items_center().gap(px(12.)).child(
        div()
            .text_size(px(12.))
            .line_height(px(18.))
            .font_weight(FontWeight::MEDIUM)
            .child(title.to_owned()),
    );
    let label = match count {
        Some(count) => label.child(
            div()
                .text_size(px(12.))
                .line_height(px(18.))
                .font_weight(FontWeight::NORMAL)
                .text_color(theme.colors.text_muted)
                .child(count.to_string()),
        ),
        None => label,
    };

    let head = match (expanded, on_toggle) {
        (Some(expanded), Some(on_toggle)) => {
            let arrow = if expanded {
                Icon::NewChevronDown
            } else {
                Icon::NewChevronRight
            };
            let trigger = div()
                .id(id)
                .flex()
                .items_center()
                .gap(px(8.))
                .cursor_pointer()
                .hover(|style| style.text_color(theme.colors.text_base))
                .on_click(move |event, window, cx| on_toggle(event, window, cx))
                .child(arrow.view(14., theme.colors.text_muted))
                .child(label);
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .child(trigger)
                .child(div().h(px(1.)).flex_1().bg(theme.colors.border_muted))
        }
        _ => div()
            .flex()
            .items_center()
            .gap(px(12.))
            .child(label)
            .child(div().h(px(1.)).flex_1().bg(theme.colors.border_muted)),
    };

    div()
        .min_h(px(24.))
        .px(px(4.))
        .flex()
        .items_center()
        .text_color(theme.colors.text_secondary)
        .child(head)
}

/// 卡片外壳：12px 圆角，layer-01 底色，0.5px 内描边；展开时描边加强。
pub fn card(theme: &Theme, open: bool) -> Div {
    let color = if open {
        theme.colors.border_strong
    } else {
        theme.colors.border_muted
    };
    div()
        .flex()
        .flex_col()
        .overflow_hidden()
        .rounded(px(12.))
        .bg(theme.colors.titlebar_bg)
        .shadow(vec![inset_hairline(color)])
}

/// 卡片头部：图标块 + 标题/元信息列 + 尾部标记。
pub fn card_head(
    theme: &Theme,
    glyph: Option<Div>,
    title: impl Into<SharedString>,
    meta: Vec<AnyElement>,
    trail: Option<Div>,
) -> Div {
    let title: SharedString = title.into();
    div()
        .w_full()
        .min_w(px(0.))
        .flex()
        .items_start()
        .gap(px(12.))
        .p(px(16.))
        .when_some(glyph, |el, glyph| el.child(glyph))
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(
                    div()
                        .min_w(px(0.))
                        .truncate()
                        .text_size(px(13.))
                        .line_height(px(20.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.colors.text_base)
                        .child(title),
                )
                .when(!meta.is_empty(), |el| {
                    el.child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(8.))
                            .text_size(px(12.))
                            .line_height(px(18.))
                            .text_color(theme.colors.text_secondary)
                            .children(meta),
                    )
                }),
        )
        .when_some(trail, |el, trail| el.child(trail))
}

/// 视觉语义色调；颜色选择收口在本模块，业务页面只选语义。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Neutral,
    Accent,
    Success,
    Warning,
    Danger,
}

impl Tone {
    /// 文字与图标使用的语义色。
    pub fn color(self, theme: &Theme) -> Rgba {
        match self {
            Self::Neutral => theme.colors.text_secondary,
            Self::Accent => theme.colors.accent,
            Self::Success => theme.colors.success,
            Self::Warning => theme.colors.warning,
            Self::Danger => theme.colors.danger,
        }
    }

    fn mark_color(self, theme: &Theme) -> Rgba {
        match self {
            Self::Neutral => theme.colors.text_muted,
            _ => self.color(theme),
        }
    }
}

/// 卡片头部的 26×26 图标块。
pub fn glyph(theme: &Theme, icon: Icon, tone: Option<Tone>) -> Div {
    let color = tone
        .map(|tone| tone.mark_color(theme))
        .unwrap_or(theme.colors.text_muted);
    div()
        .size(px(26.))
        .mt(px(1.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(8.))
        .bg(theme.colors.raised_bg)
        .child(icon.view(14., color))
}

/// 卡片元信息文本。
pub fn meta_text(theme: &Theme, text: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(12.))
        .line_height(px(18.))
        .text_color(theme.colors.text_secondary)
        .child(text.into())
}

/// 卡片元信息的高亮文本（失败、强调状态）。
pub fn meta_tone(theme: &Theme, text: impl Into<SharedString>, tone: Tone) -> Div {
    div()
        .text_size(px(12.))
        .line_height(px(18.))
        .text_color(tone.color(theme))
        .child(text.into())
}

/// 可伸缩并截断的元信息文本，用于行内的主要内容。
pub fn meta_fill(theme: &Theme, text: impl Into<SharedString>) -> Div {
    div()
        .flex_1()
        .min_w(px(0.))
        .truncate()
        .text_size(px(12.))
        .line_height(px(18.))
        .text_color(theme.colors.text_secondary)
        .child(text.into())
}

/// 6px 语义色圆点。
pub fn dot(theme: &Theme, tone: Tone) -> Div {
    div()
        .size(px(6.))
        .flex_none()
        .rounded_full()
        .bg(tone.mark_color(theme))
}

/// 元信息项之间的 2px 圆点分隔。
pub fn meta_sep(theme: &Theme) -> Div {
    div()
        .size(px(2.))
        .rounded(px(999.))
        .bg(theme.colors.text_muted)
}

/// 卡片尾部的展开箭头：展开时朝上，折叠时朝下。
pub fn trail(theme: &Theme, open: bool) -> Div {
    let icon = if open {
        Icon::NewChevronUp
    } else {
        Icon::NewChevronDown
    };
    div()
        .flex_none()
        .pt(px(1.))
        .child(icon.view(14., theme.colors.text_muted))
}

/// 卡片内嵌正文区域：左右 16px、底部 16px、纵向 12px 间距。
pub fn card_body() -> Div {
    div().flex().flex_col().gap(px(12.)).px(px(16.)).pb(px(16.))
}

/// 卡片描述行。
pub fn card_desc(theme: &Theme, text: impl Into<SharedString>) -> Div {
    div()
        .px(px(16.))
        .pb(px(12.))
        .text_size(px(12.))
        .line_height(px(18.))
        .text_color(theme.colors.text_muted)
        .child(text.into())
}

/// 卡片底部信息行。
pub fn card_foot(theme: &Theme, children: Vec<AnyElement>) -> Div {
    div()
        .min_h(px(20.))
        .flex()
        .items_center()
        .gap(px(8.))
        .px(px(16.))
        .pb(px(12.))
        .text_size(px(12.))
        .line_height(px(18.))
        .text_color(theme.colors.text_muted)
        .children(children)
}

/// 胶囊标签：高 18px、11px 弱文字、layer-02 底。
pub fn tag(theme: &Theme, label: impl Into<SharedString>) -> Div {
    div()
        .h(px(18.))
        .flex_none()
        .flex()
        .items_center()
        .px(px(8.))
        .rounded(px(999.))
        .bg(theme.colors.raised_bg)
        .text_size(px(11.))
        .line_height(px(18.))
        .text_color(theme.colors.text_secondary)
        .child(label.into())
}

/// 居中空态：40px 图标方块、13px medium 标题与 12px 提示。
pub fn empty(theme: &Theme, icon: Icon, title: &str, hint: &str) -> Div {
    div()
        .w_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(12.))
        .py(px(64.))
        .child(
            div()
                .size(px(40.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(12.))
                .bg(theme.colors.raised_bg)
                .child(icon.view(18., theme.colors.text_muted)),
        )
        .child(
            div()
                .text_size(px(13.))
                .line_height(px(20.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.colors.text_base)
                .child(title.to_owned()),
        )
        .child(
            div()
                .max_w(px(320.))
                .text_center()
                .text_size(px(12.))
                .line_height(px(18.))
                .text_color(theme.colors.text_muted)
                .child(hint.to_owned()),
        )
}

/// 返回链接：12px 弱文字，左侧带箭头。
pub fn back(
    theme: &Theme,
    id: impl Into<ElementId>,
    label: &str,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(6.))
        .text_size(px(12.))
        .line_height(px(18.))
        .text_color(theme.colors.text_muted)
        .cursor_pointer()
        .hover(|style| style.text_color(theme.colors.text_base))
        .on_click(on_click)
        .child(Icon::NewOutlineArrowLeft.view(14., theme.colors.text_muted))
        .child(SharedString::from(label.to_owned()))
}

/// 页头图标按钮：28×28、圆角 8px、悬停浅底。
pub fn icon_action(
    theme: &Theme,
    id: impl Into<ElementId>,
    icon: Icon,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    div()
        .id(id)
        .size(px(28.))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(8.))
        .cursor_pointer()
        .hover(|style| style.bg(theme.colors.overlay_hover))
        .on_click(on_click)
        .child(icon.view(16., theme.colors.text_muted))
}

/// 页头搜索输入框：高 30px、layer-02 底、0.5px 内描边，左侧放大镜图标。
pub fn search_field<K, C>(
    theme: &Theme,
    id: impl Into<ElementId>,
    query: &str,
    placeholder: &str,
    width: f32,
    focus: &FocusHandle,
    on_key: K,
    on_click: C,
) -> Stateful<Div>
where
    K: Fn(&KeyDownEvent, &mut Window, &mut App) + 'static,
    C: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    let empty = query.is_empty();
    div()
        .id(id)
        .h(px(30.))
        .w(px(width))
        .flex_shrink_0()
        .flex()
        .items_center()
        .gap(px(8.))
        .px(px(10.))
        .rounded(px(8.))
        .bg(theme.colors.main_bg)
        .shadow(vec![inset_hairline(theme.colors.border_muted)])
        .text_size(px(12.))
        .line_height(px(18.))
        .text_color(if empty {
            theme.colors.text_muted
        } else {
            theme.colors.text_base
        })
        .track_focus(focus)
        .on_key_down(on_key)
        .on_click(on_click)
        .child(Icon::NewMagnifyingGlass.view(14., theme.colors.text_muted))
        .child(if empty {
            SharedString::from(placeholder.to_owned())
        } else {
            SharedString::from(query.to_owned())
        })
}

/// 搜索输入的公共按键编辑：退格删除、可见字符追加；返回内容是否变化。
pub fn edit_query(query: &mut String, event: &KeyDownEvent) -> bool {
    let key = event.keystroke.key.to_lowercase();
    if key == "backspace" {
        return query.pop().is_some();
    }
    if let Some(ch) = event.keystroke.key_char.as_deref() {
        if !ch.is_empty() && !ch.chars().any(|c| c.is_control()) {
            query.push_str(ch);
            return true;
        }
    }
    false
}

/// 强调主按钮（小尺寸）：高 28px、对比色底、可带前置图标。
pub fn primary_button(
    theme: &Theme,
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    icon: Option<Icon>,
    disabled: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let icon = icon.map(|icon| (icon, theme.colors.contrast_fg));
    let element = action_button(theme, id, label, icon)
        .bg(theme.colors.contrast_bg)
        .text_color(theme.colors.contrast_fg)
        .font_weight(FontWeight::MEDIUM);
    if disabled {
        element.opacity(0.4).cursor_default()
    } else {
        element
            .cursor_pointer()
            .hover(|style| style.bg(theme.colors.contrast_hover_bg))
            .on_click(on_click)
    }
}

/// 中性按钮（小尺寸）：高 28px、纸面底色与 0.5px 内描边。
pub fn neutral_button(
    theme: &Theme,
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    icon: Option<Icon>,
    disabled: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let icon = icon.map(|icon| (icon, theme.colors.neutral_fg));
    let element = action_button(theme, id, label, icon)
        .bg(theme.colors.neutral_bg)
        .text_color(theme.colors.neutral_fg)
        .shadow(vec![inset_hairline(theme.colors.border_muted)]);
    if disabled {
        element.opacity(0.5).cursor_default()
    } else {
        element
            .cursor_pointer()
            .hover(|style| style.bg(theme.colors.neutral_hover_bg))
            .on_click(on_click)
    }
}

/// 幽灵按钮（小尺寸）：透明底，用于删除等弱操作；`danger` 时用危险文字色。
pub fn ghost_button(
    theme: &Theme,
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    icon: Option<Icon>,
    danger: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let color = if danger {
        theme.colors.danger
    } else {
        theme.colors.text_secondary
    };
    let content = label.into();
    let icon_color = color;
    let mut element = div()
        .id(id)
        .h(px(28.))
        .px(px(10.))
        .flex()
        .items_center()
        .justify_center()
        .gap(px(6.))
        .rounded(px(8.))
        .text_size(px(12.))
        .line_height(px(20.))
        .text_color(color)
        .cursor_pointer()
        .hover(|style| style.bg(theme.colors.overlay_hover))
        .on_click(on_click);
    if let Some(icon) = icon {
        element = element.child(icon.view(14., icon_color));
    }
    element.child(content)
}

fn action_button(
    theme: &Theme,
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    icon: Option<(Icon, Rgba)>,
) -> Stateful<Div> {
    let _ = theme;
    let content = label.into();
    let mut element = div()
        .id(id)
        .h(px(28.))
        .px(px(12.))
        .flex()
        .items_center()
        .justify_center()
        .gap(px(6.))
        .rounded(px(8.))
        .text_size(px(12.))
        .line_height(px(20.));
    if let Some((icon, color)) = icon {
        element = element.child(icon.view(14., color));
    }
    element.child(content)
}

/// 0.5px 内描边投影，颜色由调用方指定。
pub fn inset_hairline(color: Rgba) -> BoxShadow {
    BoxShadow::new(px(0.), px(0.), color.into())
        .spread_radius(px(0.5))
        .inset()
}

/// 统一样式的只读代码块（提示词、输出、答案等）。
pub fn code_block(theme: &Theme, text: impl Into<SharedString>, muted: bool) -> Div {
    div()
        .p(px(12.))
        .rounded(px(8.))
        .bg(theme.colors.raised_bg)
        .shadow(vec![inset_hairline(theme.colors.border_muted)])
        .text_size(px(12.))
        .line_height(px(20.))
        .text_color(if muted {
            theme.colors.text_secondary
        } else {
            theme.colors.text_base
        })
        .child(text.into())
}

/// 小节标题：12px medium 次级文字。
pub fn section_title(theme: &Theme, label: &str) -> Div {
    div()
        .text_size(px(12.))
        .line_height(px(18.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme.colors.text_secondary)
        .child(label.to_owned())
}

/// 小节：标题 + 内容，纵向 10px 间距。
pub fn section(theme: &Theme, label: &str, content: AnyElement) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(10.))
        .child(section_title(theme, label))
        .child(content)
}

/// 卡片描述段落：13px/22 次级文字，用于展开详情的摘要。
pub fn body_text(theme: &Theme, text: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(13.))
        .line_height(px(22.))
        .text_color(theme.colors.text_secondary)
        .child(text.into())
}

/// 13px/20 正文强调文本。
pub fn strong_text(theme: &Theme, text: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(13.))
        .line_height(px(20.))
        .text_color(theme.colors.text_base)
        .child(text.into())
}

/// 12px/18 弱提示文字。
pub fn hint(theme: &Theme, text: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(12.))
        .line_height(px(18.))
        .text_color(theme.colors.text_muted)
        .child(text.into())
}

/// 带语义色的 12px/18 提示文字。
pub fn hint_tone(theme: &Theme, text: impl Into<SharedString>, tone: Tone) -> Div {
    hint(theme, text).text_color(tone.color(theme))
}

/// 进度条式细标签：高 18px、11px medium、layer-02 底与描边。
pub fn badge_tone(theme: &Theme, label: impl Into<SharedString>, tone: Option<Tone>) -> Div {
    div()
        .h(px(18.))
        .px(px(6.))
        .flex()
        .items_center()
        .rounded(px(999.))
        .bg(theme.colors.raised_bg)
        .shadow(vec![inset_hairline(theme.colors.border_muted)])
        .text_size(px(11.))
        .line_height(px(18.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(
            tone.map(|tone| tone.color(theme))
                .unwrap_or(theme.colors.text_secondary),
        )
        .child(label.into())
}

/// 可点击的卡片头部容器：整行悬停浅底并触发回调。
pub fn card_trigger(
    theme: &Theme,
    id: impl Into<ElementId>,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    child: AnyElement,
) -> Stateful<Div> {
    div()
        .id(id)
        .cursor_pointer()
        .hover(|style| style.bg(theme.colors.hover_bg))
        .on_click(on_click)
        .child(child)
}

/// 分组纵向排列：分组之间 20px 间距。
pub fn group_stack(children: Vec<AnyElement>) -> Div {
    div().flex().flex_col().gap(px(20.)).children(children)
}

/// 卡片纵向排列：卡片之间 12px 间距。
pub fn card_stack(children: Vec<AnyElement>) -> Div {
    div().flex().flex_col().gap(px(12.)).children(children)
}

/// 列表纵向排列：条目之间 8px 间距。
pub fn list_stack(children: Vec<AnyElement>) -> Div {
    div().flex().flex_col().gap(px(8.)).children(children)
}

/// 横向行：垂直居中、8px 间距。
pub fn inline(children: Vec<AnyElement>) -> Div {
    div().flex().items_center().gap(px(8.)).children(children)
}

/// 居中单行空态提示。
pub fn empty_line(theme: &Theme, text: &str) -> Div {
    div().w_full().flex().justify_center().py(px(32.)).child(
        div()
            .text_size(px(13.))
            .line_height(px(20.))
            .text_color(theme.colors.text_muted)
            .child(text.to_owned()),
    )
}

/// 错误提示条：危险色文字与描边，右侧带重试按钮。
pub fn error_banner(
    theme: &Theme,
    id: impl Into<ElementId>,
    message: impl Into<SharedString>,
    retry_label: &str,
    on_retry: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(12.))
        .px(px(12.))
        .py(px(8.))
        .rounded(px(8.))
        .bg(theme.colors.raised_bg)
        .shadow(vec![inset_hairline(theme.colors.danger)])
        .text_size(px(12.))
        .line_height(px(18.))
        .text_color(theme.colors.danger)
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .truncate()
                .child(message.into()),
        )
        .child(neutral_button(
            theme,
            id,
            retry_label,
            None,
            false,
            on_retry,
        ))
}

/// 标签/值事实行：左侧 96px 弱标签，右侧可截断的值。
pub fn fact_row(
    theme: &Theme,
    label: impl Into<SharedString>,
    value: impl Into<SharedString>,
) -> Div {
    div()
        .flex()
        .gap(px(8.))
        .child(
            div()
                .w(px(96.))
                .flex_shrink_0()
                .text_size(px(13.))
                .line_height(px(20.))
                .text_color(theme.colors.text_muted)
                .child(label.into()),
        )
        .child(
            div()
                .min_w(px(0.))
                .truncate()
                .text_size(px(13.))
                .line_height(px(20.))
                .text_color(theme.colors.text_base)
                .child(value.into()),
        )
}

/// 事实行纵向排列：4px 间距。
pub fn fact_stack(children: Vec<AnyElement>) -> Div {
    div().flex().flex_col().gap(px(4.)).children(children)
}

/// 内嵌浅色卡片：用于处理记录等次级块。
pub fn note_card(theme: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .p(px(12.))
        .rounded(px(6.))
        .bg(theme.colors.raised_bg)
        .shadow(vec![inset_hairline(theme.colors.border_muted)])
}

/// 两端对齐的一行：左内容、可伸缩间隔、右内容。
pub fn split_row(start: AnyElement, end: AnyElement) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .child(start)
        .child(div().flex_1())
        .child(end)
}

/// 操作按钮行：可换行、垂直居中、8px 间距。
pub fn action_row(children: Vec<AnyElement>) -> Div {
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(8.))
        .children(children)
}

/// 统计格子行：可换行、10px 间距。
pub fn stat_row(children: Vec<AnyElement>) -> Div {
    div().flex().flex_wrap().gap(px(10.)).children(children)
}

/// 统计格子：11px 弱标题 + 加粗数值；`compact` 时数值使用 12px。
pub fn stat_cell(theme: &Theme, key: &str, value: impl Into<SharedString>, compact: bool) -> Div {
    div()
        .flex_1()
        .min_w(px(140.))
        .p(px(10.))
        .px(px(12.))
        .flex()
        .flex_col()
        .gap(px(4.))
        .rounded(px(8.))
        .bg(theme.colors.main_bg)
        .shadow(vec![inset_hairline(theme.colors.border_muted)])
        .child(
            div()
                .text_size(px(11.))
                .line_height(px(16.))
                .text_color(theme.colors.text_muted)
                .child(key.to_owned()),
        )
        .child(
            div()
                .min_w(px(0.))
                .truncate()
                .text_size(if compact { px(12.) } else { px(14.) })
                .line_height(px(20.))
                .font_weight(FontWeight::BOLD)
                .text_color(theme.colors.text_base)
                .child(value.into()),
        )
}

/// 内嵌行：12px/18 文字、浅色背景与 0.5px 描边。
pub fn inset_row(theme: &Theme) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(10.))
        .px(px(10.))
        .py(px(8.))
        .rounded(px(8.))
        .bg(theme.colors.main_bg)
        .shadow(vec![inset_hairline(theme.colors.border_muted)])
        .text_size(px(12.))
        .line_height(px(18.))
}

/// 提示框：浅色背景、0.5px 描边，文字按语义取色。
pub fn status_box(theme: &Theme, text: impl Into<SharedString>, tone: Tone) -> Div {
    let color = match tone {
        Tone::Neutral => theme.colors.text_muted,
        _ => tone.color(theme),
    };
    div()
        .p(px(12.))
        .rounded(px(8.))
        .bg(theme.colors.main_bg)
        .shadow(vec![inset_hairline(theme.colors.border_muted)])
        .text_size(px(12.))
        .line_height(px(18.))
        .text_color(color)
        .child(text.into())
}

/// 时间线条目：11px 时间与 12px 正文，置于浅色描边卡片内。
pub fn timeline_item(
    theme: &Theme,
    when: impl Into<SharedString>,
    text: impl Into<SharedString>,
) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .p(px(10.))
        .px(px(12.))
        .rounded(px(8.))
        .bg(theme.colors.main_bg)
        .shadow(vec![inset_hairline(theme.colors.border_muted)])
        .child(
            div()
                .text_size(px(11.))
                .line_height(px(16.))
                .text_color(theme.colors.text_muted)
                .child(when.into()),
        )
        .child(
            div()
                .text_size(px(12.))
                .line_height(px(20.))
                .text_color(theme.colors.text_base)
                .child(text.into()),
        )
}

/// 表单内容区：纵向 16px 间距与 16px 内边距。
pub fn form_body(children: Vec<AnyElement>) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(16.))
        .p(px(16.))
        .children(children)
}

/// 表单字段：纵向 6px 间距。
pub fn form_field(children: Vec<AnyElement>) -> Div {
    div().flex().flex_col().gap(px(6.)).children(children)
}

/// 表单底部：左侧说明文字、右侧操作区。
pub fn form_footer(theme: &Theme, note: impl Into<SharedString>, actions: AnyElement) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(12.))
        .px(px(16.))
        .pb(px(16.))
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .text_size(px(12.))
                .line_height(px(18.))
                .text_color(theme.colors.text_muted)
                .child(note.into()),
        )
        .child(actions)
}

/// 多行文本框外观：13px/22 文本，88px 最小高度。
pub fn text_area(theme: &Theme, text: impl Into<SharedString>, muted: bool) -> Div {
    div()
        .p(px(12.))
        .min_h(px(88.))
        .rounded(px(8.))
        .bg(theme.colors.raised_bg)
        .shadow(vec![inset_hairline(theme.colors.border_muted)])
        .text_size(px(13.))
        .line_height(px(22.))
        .text_color(if muted {
            theme.colors.text_muted
        } else {
            theme.colors.text_base
        })
        .child(text.into())
}

/// 单行选择项：13px 标题、11px 副标题与选中勾号。
pub fn option_row(
    theme: &Theme,
    id: impl Into<ElementId>,
    title: impl Into<SharedString>,
    subtitle: impl Into<SharedString>,
    active: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let row = div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(10.))
        .p(px(8.))
        .px(px(12.))
        .rounded(px(8.))
        .cursor_pointer()
        .hover(|style| style.bg(theme.colors.hover_bg))
        .on_click(on_click);
    let row = if active {
        row.bg(theme.colors.active_bg)
            .shadow(vec![inset_hairline(theme.colors.border_strong)])
    } else {
        row.shadow(vec![inset_hairline(theme.colors.border_muted)])
    };
    row.child(
        div()
            .text_size(px(13.))
            .line_height(px(18.))
            .font_weight(if active {
                FontWeight::MEDIUM
            } else {
                FontWeight::NORMAL
            })
            .text_color(theme.colors.text_base)
            .child(title.into()),
    )
    .child(
        div()
            .flex_1()
            .min_w(px(0.))
            .truncate()
            .text_size(px(11.))
            .line_height(px(16.))
            .text_color(theme.colors.text_muted)
            .child(subtitle.into()),
    )
    .when(active, |el| {
        el.child(Icon::NewCheck.view(14., theme.colors.text_base))
    })
}

/// 卡片式选择项：13px 标题与 11px 说明。
pub fn option_card(
    theme: &Theme,
    id: impl Into<ElementId>,
    title: impl Into<SharedString>,
    description: impl Into<SharedString>,
    active: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let card = div()
        .id(id)
        .flex()
        .flex_col()
        .gap(px(2.))
        .p(px(12.))
        .rounded(px(8.))
        .cursor_pointer()
        .hover(|style| style.bg(theme.colors.hover_bg))
        .on_click(on_click);
    let card = if active {
        card.bg(theme.colors.active_bg)
            .shadow(vec![inset_hairline(theme.colors.border_strong)])
    } else {
        card.shadow(vec![inset_hairline(theme.colors.border_muted)])
    };
    card.child(
        div()
            .text_size(px(13.))
            .line_height(px(18.))
            .font_weight(if active {
                FontWeight::MEDIUM
            } else {
                FontWeight::NORMAL
            })
            .text_color(theme.colors.text_base)
            .child(title.into()),
    )
    .child(
        div()
            .text_size(px(11.))
            .line_height(px(16.))
            .text_color(theme.colors.text_muted)
            .child(description.into()),
    )
}

/// 选项胶囊组容器：浅色底、0.5px 描边与 4px 间距。
pub fn chip_group(theme: &Theme, children: Vec<AnyElement>) -> Div {
    div()
        .flex()
        .flex_wrap()
        .gap(px(4.))
        .p(px(4.))
        .rounded(px(8.))
        .bg(theme.colors.raised_bg)
        .shadow(vec![inset_hairline(theme.colors.border_muted)])
        .children(children)
}

/// 单选胶囊：高 28px、12px 文字，选中时使用 layer-03 底。
pub fn chip(
    theme: &Theme,
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    selected: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    div()
        .id(id)
        .h(px(28.))
        .px(px(12.))
        .flex()
        .items_center()
        .rounded(px(8.))
        .text_size(px(12.))
        .line_height(px(18.))
        .cursor_pointer()
        .when(selected, |el| {
            el.bg(theme.colors.active_bg)
                .text_color(theme.colors.text_base)
        })
        .when(!selected, |el| {
            el.text_color(theme.colors.text_secondary)
                .hover(|style| style.bg(theme.colors.hover_bg))
        })
        .on_click(on_click)
        .child(label.into())
}

/// 路由内顶部横条：左侧面包屑/返回、右侧操作区，底部细分隔线。
/// 对应 Electron `workspace.css` 的 `.kb-topbar`。
pub fn topbar(theme: &Theme, left: Vec<AnyElement>, right: Vec<AnyElement>) -> Div {
    div()
        .flex_shrink_0()
        .h(px(54.))
        .px(px(40.))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(18.))
        .border_b_1()
        .border_color(theme.colors.border_muted)
        .child(div().flex().items_center().gap(px(12.)).children(left))
        .child(div().flex().items_center().gap(px(18.)).children(right))
}

/// 面包屑：13px 粗体主标题 + 11px 弱文字尾部。
pub fn crumb(theme: &Theme, strong: &str, tail: &str) -> Div {
    div()
        .flex()
        .items_baseline()
        .gap(px(10.))
        .child(
            div()
                .text_size(px(13.))
                .line_height(px(18.))
                .font_weight(FontWeight::BOLD)
                .text_color(theme.colors.text_base)
                .child(strong.to_owned()),
        )
        .child(
            div()
                .text_size(px(11.))
                .line_height(px(16.))
                .text_color(theme.colors.text_weak)
                .child(tail.to_owned()),
        )
}

/// 下划线搜索框：高 30px、透明底、底部 1px 描边，左侧放大镜图标。
pub fn line_search<K, C>(
    theme: &Theme,
    id: impl Into<ElementId>,
    query: &str,
    placeholder: &str,
    width: f32,
    focus: &FocusHandle,
    on_key: K,
    on_click: C,
) -> Stateful<Div>
where
    K: Fn(&KeyDownEvent, &mut Window, &mut App) + 'static,
    C: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    let empty = query.is_empty();
    div()
        .id(id)
        .h(px(30.))
        .w(px(width))
        .flex_shrink_0()
        .flex()
        .items_center()
        .gap(px(7.))
        .px(px(2.))
        .border_b_1()
        .border_color(theme.colors.border_muted)
        .text_size(px(12.))
        .line_height(px(18.))
        .text_color(if empty {
            theme.colors.text_muted
        } else {
            theme.colors.text_base
        })
        .track_focus(focus)
        .on_key_down(on_key)
        .on_click(on_click)
        .child(Icon::NewMagnifyingGlass.view(13., theme.colors.text_weak))
        .child(if empty {
            SharedString::from(placeholder.to_owned())
        } else {
            SharedString::from(query.to_owned())
        })
}

/// 文字排序按钮：11px 次级文字，右侧带向下箭头。
pub fn sort_line(
    theme: &Theme,
    id: impl Into<ElementId>,
    label: &str,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(6.))
        .py(px(4.))
        .cursor_pointer()
        .text_size(px(11.))
        .line_height(px(16.))
        .text_color(theme.colors.text_secondary)
        .hover(|style| style.text_color(theme.colors.text_base))
        .on_click(on_click)
        .child(label.to_owned())
        .child(Icon::NewChevronDown.view(11., theme.colors.text_muted))
}

/// 页脚说明：顶部分隔线与 11px 弱文字。
pub fn foot_note(theme: &Theme, text: impl Into<SharedString>) -> Div {
    div()
        .mt(px(28.))
        .pt(px(18.))
        .border_t_1()
        .border_color(theme.colors.border_muted)
        .text_size(px(11.))
        .line_height(px(16.))
        .text_color(theme.colors.text_weak)
        .child(text.into())
}
