// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use gpui::{Div, ElementId, MouseButton, Stateful, div, prelude::*, px};

use theme::Theme;

use super::blur_on_press;

/// 弹出菜单与 composer 浮层圆角：`--radius-lg` / `--radius-popover` (12px)。
const OVERLAY_RADIUS: f32 = 12.;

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

/// 浮层表面：在 [`surface`] 材质之上屏蔽背景命中、鼠标按下与点击。
///
/// 浮层盖在页面之上时，背景元素与窗口级鼠标监听（例如会话页的选区层）
/// 都不应收到按下事件；冒泡阶段在此收口，避免点击浮层穿透到背景。
/// 点击在子元素自身回调之后才冒泡到这里，因此不会影响浮层内控件。
pub fn floating(theme: &Theme, id: impl Into<ElementId>) -> Stateful<Div> {
    overlay_surface(id.into(), surface(theme))
}

/// composer 浮层表面：对齐 Electron `overlay.css` 的 `.composer-overlay-surface`。
/// 无独立描边，圆角 12px；底色用 `raised_bg` 对齐 `--v2-material-surface-strong-opaque`
/// （layer-02）；投影为 hairline 外圈叠加 `--v2-elevation-floating`。
pub fn composer_overlay(theme: &Theme, id: impl Into<ElementId>) -> Stateful<Div> {
    overlay_surface(
        id.into(),
        div()
            .rounded(px(OVERLAY_RADIUS))
            .bg(theme.colors.raised_bg)
            .shadow(theme.composer_overlay_shadow()),
    )
}

fn overlay_surface(id: ElementId, panel: Div) -> Stateful<Div> {
    panel
        .id(id)
        .occlude()
        .on_mouse_down(MouseButton::Left, |_, window, cx| {
            blur_on_press(window, cx);
            cx.stop_propagation();
        })
        .on_mouse_down(MouseButton::Right, |_, window, cx| {
            blur_on_press(window, cx);
            cx.stop_propagation();
        })
        .on_click(|_, _, cx| cx.stop_propagation())
}
