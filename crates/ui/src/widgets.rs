// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 基础控件库：纯 GPUI `div` 样式组合，颜色全部来自 [`crate::theme::Theme`]，
//! 尺寸、圆角与字号注明所对应的 CSS 控件规则或 token。

use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use gpui::{
    Animation, AnimationExt, App, ClickEvent, CursorStyle, Div, ElementId, FontWeight,
    IntoElement, Rgba, SharedString, Stateful, Window, div, prelude::*, px,
};

use crate::theme::Theme;

/// spinner 动画使用唯一 ElementId，避免多个加载指示器共享动画状态。
static SPINNER_ID: AtomicUsize = AtomicUsize::new(0);

/// 标题栏侧边栏开关：28×28、圆角 8px、悬停叠加 `hover_bg`。
/// 图标取自 Electron 的 `layout-left-full`，静息色用次级图标色。
pub fn sidebar_toggle(theme: &Theme) -> Stateful<Div> {
    div()
        .id("sidebar-toggle")
        .size(px(28.))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(8.))
        .cursor_pointer()
        .hover(|style| style.bg(theme.colors.hover_bg))
        .child(crate::icons::Icon::LayoutLeftFull.view(16., theme.colors.text_muted))
}

pub fn icon_chip(theme: &Theme, glyph: &'static str) -> Div {
    div()
        .size(px(26.))
        // --radius-md: 8px；GPUI 的 rounded_md 基于 rem，这里显式取 token 值。
        .rounded(px(8.))
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(13.))
        .text_color(theme.colors.text_secondary)
        .cursor_pointer()
        .hover(|style| style.bg(theme.colors.hover_bg))
        .child(glyph)
}

pub fn tab_chip(theme: &Theme, label: &'static str, selected: bool) -> Div {
    div()
        .h(px(26.))
        .px_2()
        .flex()
        .items_center()
        .rounded(px(8.))
        .text_size(px(12.))
        .when(selected, |el| {
            el.bg(theme.colors.raised_bg)
                .text_color(theme.colors.text_base)
        })
        .when(!selected, |el| {
            el.text_color(theme.colors.text_secondary)
                .cursor_pointer()
                .hover(|style| style.bg(theme.colors.hover_bg))
        })
        .child(label)
}

pub fn section_label(theme: &Theme, label: &'static str) -> Div {
    div()
        .h(theme.layout.section_height)
        .px_2()
        .flex()
        .items_center()
        .text_size(px(12.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme.colors.text_secondary)
        .child(label)
}

/// 按钮视觉变体，对应 button.css 的 `data-variant`。
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ButtonVariant {
    /// 主按钮：--v2-background-bg-contrast（深色覆盖为纸面反色）
    Primary,
    /// 次级按钮：纸面底（neutral）
    Secondary,
    /// 幽灵按钮：透明底
    Ghost,
    /// 危险按钮：纸面底 + --v2-state-fg-danger
    Danger,
}

/// 徽章外观，对应 badge.css 的 `data-variant`。
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BadgeVariant {
    /// 默认中性：layer-02 底 + border-base 描边
    Neutral,
    /// 强调色：--v2-background-bg-accent 底 + 反色文字
    Accent,
    /// 弱化：layer-03 底、无描边
    Subtle,
}

/// 通用按钮：normal 尺寸（高 30px、左右内边距 12px、圆角 8px、字号 12px、
/// 行高 20px、内间距 6px），来源 button.css [data-component="button-v2"]。
/// `disabled` 时按 CSS 取 0.4 / 0.5 透明度并隐藏悬停效果。
pub fn button(
    theme: &Theme,
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    variant: ButtonVariant,
    disabled: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let colors = theme.colors;
    let label: SharedString = label.into();
    let (bg, fg, hover_bg, border) = match variant {
        ButtonVariant::Primary => (
            Some(colors.contrast_bg),
            colors.contrast_fg,
            colors.contrast_hover_bg,
            None,
        ),
        ButtonVariant::Secondary => (
            Some(colors.neutral_bg),
            colors.neutral_fg,
            colors.neutral_hover_bg,
            Some(colors.border_muted),
        ),
        ButtonVariant::Ghost => (None, colors.text_base, colors.overlay_hover, None),
        ButtonVariant::Danger => (
            Some(colors.paper_bg),
            colors.danger,
            colors.paper_hover_bg,
            Some(colors.border_muted),
        ),
    };

    let base = div()
        .id(id)
        .h(px(30.))
        .px(px(12.))
        .flex()
        .items_center()
        .justify_center()
        .gap(px(6.))
        .rounded(px(8.))
        .text_size(px(12.))
        .line_height(px(20.))
        .font_weight(FontWeight::NORMAL)
        .text_color(fg)
        .when_some(bg, |el, color| el.bg(color))
        .when_some(border, |el, color| {
            // CSS 用 inset hairline 描边 --v2-border-border-muted。
            el.border(px(1.)).border_color(color)
        })
        .child(label);

    if disabled {
        let opacity = match variant {
            ButtonVariant::Primary => 0.4,
            _ => 0.5,
        };
        base.opacity(opacity)
            .cursor(CursorStyle::OperationNotAllowed)
    } else {
        base.cursor_pointer()
            .hover(move |style| style.bg(hover_bg))
            .on_click(on_click)
    }
}

/// 图标按钮：ghost-muted 外观、normal 尺寸 24×24、圆角 8px，
/// 图标色取 `--v2-icon-icon-muted`（text_muted），悬停叠加 overlay-hover。
/// 来源 icon-button.css [data-size="normal"] / [data-variant="ghost-muted"]。
pub fn icon_button(
    theme: &Theme,
    id: impl Into<ElementId>,
    glyph: &'static str,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    div()
        .id(id)
        .size(px(24.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(8.))
        .text_size(px(14.))
        .line_height(px(20.))
        .text_color(theme.colors.text_muted)
        .cursor_pointer()
        .hover(|style| style.bg(theme.colors.overlay_hover))
        .on_click(on_click)
        .child(glyph)
}

/// 文本输入框外壳：高 28px、宽 280px、左右内边距 8px、圆角 --radius-lg (12px)、
/// 字号 14px、底色 --v2-background-bg-base、投影 --v2-elevation-input。
/// 来源 text-input.css [data-component="text-input-v2"]；
/// 光标与焦点状态由调用方挂载到返回的元素上。
pub fn text_input(theme: &Theme, value: &str, placeholder: &str, disabled: bool) -> Div {
    input_shell(theme, value, placeholder, disabled, None)
}

/// 搜索输入框外壳：与文本输入框共用外观，前置搜索图标占位字形。
/// 来源 text-input.css；图标色取 --v2-icon-icon-muted。
pub fn search_input(theme: &Theme, value: &str, placeholder: &str) -> Div {
    input_shell(theme, value, placeholder, false, Some("⌕"))
}

fn input_shell(
    theme: &Theme,
    value: &str,
    placeholder: &str,
    disabled: bool,
    leading: Option<&'static str>,
) -> Div {
    let colors = theme.colors;
    let empty = value.is_empty();
    let text: SharedString = if empty {
        placeholder.to_owned().into()
    } else {
        value.to_owned().into()
    };
    let text_color = if empty {
        colors.text_muted
    } else {
        colors.text_base
    };

    let shell = div()
        .h(px(28.))
        .w(px(280.))
        .flex()
        .items_center()
        .gap(px(8.))
        .px(px(8.))
        .rounded(px(12.))
        .bg(colors.main_bg)
        .shadow(theme.input_shadow())
        .text_size(px(14.))
        .line_height(px(20.))
        .text_color(text_color);

    let shell = match leading {
        Some(glyph) => shell.child(
            div()
                .flex_shrink_0()
                .text_size(px(14.))
                .line_height(px(20.))
                .text_color(colors.text_muted)
                .child(glyph),
        ),
        None => shell,
    };

    let shell = shell.child(text);
    if disabled {
        shell.opacity(0.5).cursor(CursorStyle::OperationNotAllowed)
    } else {
        shell.cursor(CursorStyle::IBeam)
    }
}

/// 复选框：控件 16×16、圆角 --radius-sm (6px)、1px 边框 border-base（悬停 border-strong），
/// 选中底色 --v2-system-accent（悬停 system-accent-hover），勾选标记取 --v2-grey-50。
/// 标签 12px、行高 18px（12 × --line-height-large 150%）、行间距 12px。
/// 来源 checkbox.css [data-component="checkbox"]。
pub fn checkbox(
    theme: &Theme,
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    checked: bool,
    disabled: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let colors = theme.colors;
    let label: SharedString = label.into();

    let control = div()
        .size(px(16.))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(6.))
        .when(!checked, |el| {
            el.border(px(1.)).border_color(colors.border_base)
        })
        .when(checked, |el| el.bg(colors.system_accent))
        .when(checked, |el| {
            el.child(
                div()
                    .text_size(px(11.))
                    .line_height(px(12.))
                    .text_color(colors.on_accent)
                    .child("✓"),
            )
        });

    let control = if disabled {
        control
    } else if checked {
        control.hover(move |style| style.bg(colors.system_accent_hover))
    } else {
        control.hover(move |style| {
            style
                .border_color(colors.border_strong)
                .bg(colors.overlay_hover)
        })
    };

    let row = div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(12.))
        .child(control)
        .child(
            div()
                .text_size(px(12.))
                .line_height(px(18.))
                .font_weight(FontWeight::NORMAL)
                .text_color(colors.text_base)
                .child(label),
        );

    if disabled {
        row.opacity(0.5).cursor(CursorStyle::OperationNotAllowed)
    } else {
        row.cursor_pointer().on_click(on_click)
    }
}

/// 开关：轨道 24×16、内边距 2px、全圆角（--radius-pill 999px），
/// 关闭态底色 --v2-background-bg-layer-04（send_bg），开启态 --v2-background-bg-accent；
/// 滑块 12×12，关闭态 --v2-grey-200、开启态 --v2-grey-300，右移 8px。
/// 标签 12px、行高 18px、文字 --v2-text-text-faint（text_muted）、间距 8px。
/// 来源 switch.css [data-component="switch"]。
pub fn switch(
    theme: &Theme,
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    checked: bool,
    disabled: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let colors = theme.colors;
    let label: SharedString = label.into();
    let track_bg = if checked {
        colors.accent_bg
    } else {
        colors.send_bg
    };
    let thumb_bg = if checked {
        colors.switch_thumb_on
    } else {
        colors.switch_thumb
    };

    let control = div()
        .w(px(24.))
        .h(px(16.))
        .flex_shrink_0()
        .flex()
        .items_center()
        .p(px(2.))
        .rounded(px(999.))
        .bg(track_bg)
        .child(
            div()
                .size(px(12.))
                .rounded(px(999.))
                .bg(thumb_bg)
                .when(checked, |el| el.ml(px(8.))),
        );

    let row = div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(8.))
        .child(control)
        .child(
            div()
                .text_size(px(12.))
                .line_height(px(18.))
                .font_weight(FontWeight::NORMAL)
                .text_color(colors.text_muted)
                .child(label),
        );

    if disabled {
        row.opacity(0.5).cursor(CursorStyle::OperationNotAllowed)
    } else {
        row.cursor_pointer().on_click(on_click)
    }
}

/// 分段控件：轨道高 28px、内边距 2px、圆角 8px，底色取 segmented_track
/// （浅色 --v2-alpha-light-30，深色 grey-1100 36% 透明）；
/// 每项高 24px、左右内边距 12px、圆角 --radius-sm (6px)、字号 13px、行高 20px；
/// 选中滑块底色 segmented_pill，选中文字 text_base，未选中文字用 text_secondary
/// 近似 CSS 的 text-base 68% 透明；未选中项悬停底色 segmented_hover。
/// 来源 segmented-control.css [data-slot="segmented-control-v2"]。
pub fn segmented(
    theme: &Theme,
    id: &'static str,
    options: &[&str],
    selected: usize,
    on_select: impl Fn(usize, &mut Window, &mut App) + Clone + 'static,
) -> Div {
    let colors = theme.colors;
    let items = options.iter().enumerate().fold(
        div()
            .h(px(28.))
            .p(px(2.))
            .flex()
            .items_center()
            .rounded(px(8.))
            .bg(colors.segmented_track),
        |track, (index, label)| {
            let label: SharedString = (*label).to_owned().into();
            let active = index == selected;
            let item = div()
                .id((id, index))
                .h(px(24.))
                .px(px(12.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(6.))
                .text_size(px(13.))
                .line_height(px(20.))
                .font_weight(FontWeight::NORMAL)
                .text_color(if active {
                    colors.text_base
                } else {
                    colors.text_secondary
                })
                .child(label);

            let item = if active {
                item.bg(colors.segmented_pill)
            } else {
                let on_select = on_select.clone();
                item.cursor_pointer()
                    .hover(move |style| {
                        style
                            .bg(colors.segmented_hover)
                            .text_color(colors.text_base)
                    })
                    .on_click(move |_, window, cx| on_select(index, window, cx))
            };
            track.child(item)
        },
    );
    items
}

/// 列表行：高度 / 圆角 / 左右内边距取 Layout::menu_item_*（30px / 8px / 8px），
/// 来源 menu.css 菜单项规则；悬停底色 menu_item_hover，选中底色 raised_bg，
/// 文字取 text_main（--v2-replica-text-main）。
pub fn list_row(
    theme: &Theme,
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    selected: bool,
    disabled: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let label: SharedString = label.into();
    let row = div()
        .id(id)
        .h(theme.layout.menu_item_height)
        .px(theme.layout.menu_item_padding)
        .flex()
        .items_center()
        .rounded(theme.layout.menu_item_radius)
        .text_size(px(13.))
        .line_height(px(20.))
        .font_weight(FontWeight::NORMAL)
        .text_color(if selected {
            theme.colors.text_base
        } else {
            theme.colors.text_main
        })
        .child(label);

    let row = if selected {
        row.bg(theme.colors.raised_bg)
    } else {
        row.cursor_pointer()
            .hover(|style| style.bg(theme.colors.menu_item_hover))
    };

    if disabled {
        row.opacity(0.45).cursor(CursorStyle::OperationNotAllowed)
    } else {
        row.on_click(on_click)
    }
}

/// 徽章：高 16px、左右内边距 4px、圆角 --radius-xs (4px)、字号 12px、
/// 字重 medium、元素间距 4px。来源 badge.css [data-component="tag"]。
pub fn badge(theme: &Theme, label: impl Into<SharedString>, variant: BadgeVariant) -> Div {
    let colors = theme.colors;
    let label: SharedString = label.into();
    let (bg, fg, border) = match variant {
        BadgeVariant::Neutral => (
            colors.raised_bg,
            colors.text_secondary,
            Some(colors.border_base),
        ),
        BadgeVariant::Accent => (colors.accent_bg, colors.on_accent, None),
        BadgeVariant::Subtle => (colors.active_bg, colors.text_secondary, None),
    };

    div()
        .h(px(16.))
        .px(px(4.))
        .flex()
        .items_center()
        .justify_center()
        .gap(px(4.))
        .rounded(px(4.))
        .bg(bg)
        .when_some(border, |el, color| el.border(px(1.)).border_color(color))
        .text_size(px(12.))
        // CSS line-height: 1；这里用 16px 避免固定高度内裁切字形。
        .line_height(px(16.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(fg)
        .child(label)
}

/// 浮起表面：弹出层与对话框共用的材质。
/// 圆角 --radius-popover (12px)；底色用 menu_bg 作为 --v2-material-surface-strong
/// 的不透明近似；1px 描边 border-base；投影取 menu_shadow()（--v2-elevation-floating）。
/// 来源 popover.css [data-component="popover-content"] 与 dialog.css [data-slot="dialog-container"]。
pub fn surface(theme: &Theme) -> Div {
    div()
        .rounded(px(12.))
        .bg(theme.colors.menu_bg)
        .border(px(1.))
        .border_color(theme.colors.border_base)
        .shadow(theme.menu_shadow())
}

/// 内容卡片：内边距上 10px / 左右 12px、10px、下 10px（card.css --card-pad-*），
/// 圆角 --radius-md (8px)，字号 --font-size-base (14px)，行高 21px
/// （14px × --line-height-large 150%），元素间距 8px。
/// card.css 默认透明，这里取 --v2-background-bg-layer-02 (raised_bg) 作为独立卡片表面。
pub fn card(theme: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .rounded(px(8.))
        .bg(theme.colors.raised_bg)
        .pt(px(10.))
        .pb(px(10.))
        .pl(px(10.))
        .pr(px(12.))
        .text_size(px(14.))
        .line_height(px(21.))
        .font_weight(FontWeight::NORMAL)
        .text_color(theme.colors.text_base)
}

/// 对话框表面：在 surface 基础上按 dialog.css 固定 480px 阅读宽度，
/// 纵向排列并裁剪溢出；内部间距遵循 dialog.css（头部 20/24/12、正文 0/24/20、底部 8/24/20）。
pub fn dialog(theme: &Theme) -> Div {
    surface(theme)
        .w(px(480.))
        .flex()
        .flex_col()
        .overflow_hidden()
}

/// 弹出层表面：在 surface 基础上按 popover.css 约束 200–320px 宽度，
/// 内边距 12px、纵向间距 8px（popover.css body padding 与 header gap）。
pub fn popover(theme: &Theme) -> Div {
    surface(theme)
        .min_w(px(200.))
        .max_w(px(320.))
        .p(px(12.))
        .flex()
        .flex_col()
        .gap(px(8.))
}

/// 空状态占位：纵向居中，间距 8px、内边距 24px；
/// 标题 14px / 20px medium（--font-size-base / --line-height-compact），
/// 描述 13px / 20px（checkbox description 字号，--line-height-compact），
/// 描述文字取 text_secondary（--v2-text-text-muted）。
pub fn empty_state(
    theme: &Theme,
    title: impl Into<SharedString>,
    description: impl Into<SharedString>,
) -> Div {
    let title: SharedString = title.into();
    let description: SharedString = description.into();

    div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(8.))
        .p(px(24.))
        .child(
            div()
                .text_size(px(14.))
                .line_height(px(20.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.colors.text_base)
                .child(title),
        )
        .child(
            div()
                .text_size(px(13.))
                .line_height(px(20.))
                .font_weight(FontWeight::NORMAL)
                .text_color(theme.colors.text_secondary)
                .child(description),
        )
}

/// 加载指示器：20×20 的 8 点环形旋转，周期 900ms 无限循环（loader.css），
/// 颜色取 --v2-icon-icon-muted（text_muted），透明度沿旋转方向衰减。
pub fn spinner(theme: &Theme) -> impl IntoElement {
    let color = theme.colors.text_muted;
    let id = ("spinner", SPINNER_ID.fetch_add(1, Ordering::Relaxed));
    let animation = Animation::new(Duration::from_millis(900)).repeat_synced();
    spinner_dots(color, 0.0)
        .with_animation(id, animation, move |_, delta| spinner_dots(color, delta))
}

fn spinner_dots(color: Rgba, phase: f32) -> Div {
    (0..8).fold(div().relative().size(px(20.)), |ring, i| {
        let angle = i as f32 * std::f32::consts::FRAC_PI_4;
        // 圆点沿半径 7.5px 的圆环排布，圆心 (10, 10)，点径 2px。
        let x = 10.0 + 7.5 * angle.cos() - 1.0;
        let y = 10.0 + 7.5 * angle.sin() - 1.0;
        let distance = (phase * 8.0 - i as f32).rem_euclid(8.0) / 8.0;
        ring.child(
            div()
                .absolute()
                .left(px(x))
                .top(px(y))
                .size(px(2.))
                .rounded(px(999.))
                .bg(color)
                .opacity(0.15 + 0.85 * (1.0 - distance)),
        )
    })
}

/// 紧凑操作按钮：高 28px、左右内边距 12px、圆角 8px、字号 12px。
/// `primary` 用发送键底色，次级用抬升底色；用于业务屏内的主次操作。
pub fn compact_button(
    theme: &Theme,
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    primary: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let colors = theme.colors;
    let element = div()
        .id(id)
        .h(px(28.))
        .px_3()
        .flex()
        .items_center()
        .justify_center()
        .rounded_md()
        .border_1()
        .border_color(colors.hairline)
        .text_size(px(12.))
        .cursor_pointer()
        .on_click(on_click)
        .child(label.into());

    if primary {
        element
            .bg(colors.send_bg)
            .text_color(colors.text_base)
            .hover(move |style| style.bg(colors.active_bg))
    } else {
        element
            .bg(colors.raised_bg)
            .text_color(colors.text_base)
            .hover(move |style| style.bg(colors.hover_bg))
    }
}

/// 强调主按钮：高 30px、左右内边距 12px、强调色底与反色文字、字重 medium，
/// 悬停降到 0.9 透明度；用于连接对话框等引导流程的主操作。
pub fn accent_button(
    theme: &Theme,
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    div()
        .id(id)
        .h(px(30.))
        .px(px(12.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(theme.layout.menu_item_radius)
        .bg(theme.colors.accent)
        .text_color(theme.colors.main_bg)
        .text_size(px(12.))
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .hover(|style| style.opacity(0.9))
        .on_click(on_click)
        .child(label.into())
}

/// 轻微文字按钮：高 28px、左右内边距 10px、圆角 8px、次级文字色，
/// 无边框无底色，悬停叠加 `hover_bg`；用于“返回”等次要操作。
pub fn subtle_button(
    theme: &Theme,
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    div()
        .id(id)
        .h(px(28.))
        .px(px(10.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(theme.layout.menu_item_radius)
        .text_color(theme.colors.text_secondary)
        .text_size(px(12.))
        .cursor_pointer()
        .hover(|style| style.bg(theme.colors.hover_bg))
        .on_click(on_click)
        .child(label.into())
}

/// 带图标徽章的空状态：40px 圆角图标框 + 标题 + 提示文案，纵向居中并撑满剩余空间。
pub fn empty_state_with_icon(
    theme: &Theme,
    glyph: &'static str,
    title: &str,
    hint: &str,
) -> Div {
    div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_2()
        .py_10()
        .flex_grow_1()
        .child(
            div()
                .size(px(40.))
                .rounded_lg()
                .flex()
                .items_center()
                .justify_center()
                .bg(theme.colors.raised_bg)
                .text_size(px(16.))
                .text_color(theme.colors.text_muted)
                .child(glyph),
        )
        .child(
            div()
                .text_size(px(13.))
                .font_weight(FontWeight::MEDIUM)
                .child(title.to_owned()),
        )
        .child(
            div()
                .max_w(px(320.))
                .text_size(px(12.))
                .text_color(theme.colors.text_muted)
                .child(hint.to_owned()),
        )
}

/// 统计卡片：固定 180px 宽、内边距 12px、圆角 8px、抬升底色与发丝描边，
/// 上方 11px 弱化标签，下方 13px 数值。
pub fn stat(theme: &Theme, label: impl Into<SharedString>, value: impl Into<SharedString>) -> Div {
    div()
        .w(px(180.))
        .flex()
        .flex_col()
        .gap_1()
        .p_3()
        .rounded_md()
        .bg(theme.colors.raised_bg)
        .border_1()
        .border_color(theme.colors.hairline)
        .child(
            div()
                .text_size(px(11.))
                .text_color(theme.colors.text_muted)
                .child(label.into()),
        )
        .child(
            div()
                .text_size(px(13.))
                .text_color(theme.colors.text_base)
                .child(value.into()),
        )
}

/// 带小标题的内容分组：12px medium 次级标题 + 8px 间距的内容。
pub fn group_section(
    theme: &Theme,
    title: impl Into<SharedString>,
    content: impl IntoElement,
) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(
            div()
                .text_size(px(12.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.colors.text_secondary)
                .child(title.into()),
        )
        .child(content)
}

/// 字段标签：12px medium 次级文字，用于表单分组标题。
pub fn field_label(theme: &Theme, label: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(12.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme.colors.text_secondary)
        .child(label.into())
}

/// 只读输入框外壳：高 32px、左右内边距 12px、圆角 8px、
/// 抬升底色与发丝描边、13px 正文字号。
pub fn input_box(theme: &Theme, value: impl Into<SharedString>) -> Div {
    div()
        .h(px(32.))
        .px_3()
        .flex()
        .items_center()
        .rounded_md()
        .bg(theme.colors.raised_bg)
        .border_1()
        .border_color(theme.colors.hairline)
        .text_size(px(13.))
        .text_color(theme.colors.text_base)
        .child(value.into())
}

/// 步骤标记：22px 圆形序号 + 步骤文案；当前步骤用发送键底色与主文字色。
pub fn step_chip(
    theme: &Theme,
    index: u32,
    label: impl Into<SharedString>,
    current: bool,
) -> Div {
    div()
        .flex()
        .items_center()
        .gap_2()
        .child(
            div()
                .size(px(22.))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(if current {
                    theme.colors.send_bg
                } else {
                    theme.colors.raised_bg
                })
                .text_size(px(11.))
                .text_color(if current {
                    theme.colors.text_base
                } else {
                    theme.colors.text_muted
                })
                .child(index.to_string()),
        )
        .child(
            div()
                .text_size(px(12.))
                .text_color(if current {
                    theme.colors.text_base
                } else {
                    theme.colors.text_muted
                })
                .child(label.into()),
        )
}

/// 命令面板建议行：30px 最小高度、左右内边距 8px、圆角 8px、13px 正文，
/// 左侧 18px 字形槽 + 可截断的标题与 11px 弱化描述；选中行用抬升底色。
#[allow(clippy::too_many_arguments)]
pub fn suggestion_row(
    theme: &Theme,
    id: impl Into<ElementId>,
    glyph: &'static str,
    glyph_color: Rgba,
    label: impl Into<SharedString>,
    description: impl Into<SharedString>,
    selected: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let description: SharedString = description.into();
    let row = div()
        .id(id)
        .min_h(px(30.))
        .px(px(8.))
        .py(px(4.))
        .flex()
        .items_center()
        .gap(px(8.))
        .rounded(px(8.))
        .text_size(px(13.))
        .line_height(px(20.))
        .text_color(theme.colors.text_base)
        .cursor_pointer()
        .when(selected, |el| el.bg(theme.colors.raised_bg))
        .when(!selected, |el| {
            el.hover(|style| style.bg(theme.colors.menu_item_hover))
        })
        .on_click(on_click)
        .child(
            div()
                .flex_shrink_0()
                .w(px(18.))
                .flex()
                .justify_center()
                .text_size(px(12.))
                .text_color(glyph_color)
                .child(glyph),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .flex()
                .flex_col()
                .child(div().truncate().child(label.into()))
                .when(!description.is_empty(), |el| {
                    el.child(
                        div()
                            .truncate()
                            .text_size(px(11.))
                            .line_height(px(16.))
                            .text_color(theme.colors.text_muted)
                            .child(description),
                    )
                }),
        );

    row
}
