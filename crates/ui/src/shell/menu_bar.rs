// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 标题栏自绘菜单栏视觉组件（对应 `shell/titlebar/windows-menu.tsx`）。
//!
//! 只接收借用式菜单数据与 [`MenuBarAction`] 回调；开合状态、焦点与平台菜单
//! 动作分发由 app 层的实体负责。交互约定：点击触发器开合，已打开时悬停到其他
//! 触发器直接切换；点击面板外区域或按 Esc 关闭；面板与菜单行阻止鼠标按下事件
//! 继续传播，避免穿透到标题栏触发拖窗。

use gpui::{
    Anchor, AnchoredPositionMode, AnyElement, App, ClickEvent, Div, MouseButton, MouseDownEvent,
    MouseMoveEvent, SharedString, Stateful, Window, anchored, deferred, div, point, prelude::*, px,
};

use crate::theme::Theme;

/// 菜单栏中的可点击菜单项。
pub struct MenuItemView {
    pub key: &'static str,
    pub label: &'static str,
    pub shortcut: Option<SharedString>,
    /// 未实现的菜单项灰显且不响应点击。
    pub disabled: bool,
}

/// 菜单中的一行：分隔线或菜单项。
pub enum MenuEntryView {
    Separator,
    Item(MenuItemView),
}

/// 顶层菜单。
pub struct MenuView {
    pub id: &'static str,
    pub label: &'static str,
    pub entries: Vec<MenuEntryView>,
}

/// 菜单栏交互动作；只携带菜单或菜单项的静态键。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuBarAction {
    Toggle(&'static str),
    Hover(&'static str),
    Close,
    Select(&'static str),
}

/// 渲染菜单栏容器；焦点追踪与 Esc 监听由调用方挂到返回的容器上。
pub fn render<F>(
    theme: &Theme,
    menus: &[MenuView],
    open: Option<&'static str>,
    on_action: F,
) -> Stateful<Div>
where
    F: Fn(MenuBarAction, &mut Window, &mut App) + Clone + 'static,
{
    let triggers = menus
        .iter()
        .map(|definition| trigger(theme, definition, open == Some(definition.id), &on_action))
        .collect::<Vec<_>>();
    div()
        .id("app-menu-bar")
        .flex()
        .items_center()
        .gap_0p5()
        .children(triggers)
}

fn trigger<F>(theme: &Theme, definition: &MenuView, open: bool, on_action: &F) -> AnyElement
where
    F: Fn(MenuBarAction, &mut Window, &mut App) + Clone + 'static,
{
    let id = definition.id;
    let toggle_handler = on_action.clone();
    let on_toggle = move |event: &MouseDownEvent, window: &mut Window, cx: &mut App| {
        if event.button != MouseButton::Left {
            return;
        }
        // 拦住菜单面板的“点外关闭”和标题栏的拖窗监听，切换只需一次状态变更。
        cx.stop_propagation();
        toggle_handler(MenuBarAction::Toggle(id), window, cx);
    };
    let hover_handler = on_action.clone();
    let on_hover = move |_: &MouseMoveEvent, window: &mut Window, cx: &mut App| {
        hover_handler(MenuBarAction::Hover(id), window, cx);
    };

    div()
        .relative()
        .flex()
        // 绝对定位的 anchored 在 flex 容器里按交叉轴居中计算静态位置，
        // 会把 Local 锚点推到面板上半高处；起点对齐才能锚在触发按钮左上角。
        .items_start()
        .child(
            div()
                .id(format!("menu-trigger-{id}"))
                .flex()
                .items_center()
                .h(theme.layout.menu_trigger_height)
                .px(theme.layout.menu_item_padding)
                .rounded(theme.layout.menu_item_radius)
                .text_size(px(13.))
                .line_height(px(20.))
                .text_color(if open {
                    theme.colors.text_base
                } else {
                    theme.colors.menu_bar_text
                })
                .when(open, |el| el.bg(theme.colors.raised_bg))
                .when(!open, |el| {
                    el.hover(|style| {
                        style
                            .bg(theme.colors.hover_bg)
                            .text_color(theme.colors.text_base)
                    })
                })
                .cursor_pointer()
                // 挡住标题栏的 Drag 命中区，Windows 才会把点击交给客户区。
                .occlude()
                .capture_any_mouse_down(on_toggle)
                .on_mouse_move(on_hover)
                .child(definition.label),
        )
        .when(open, |el| {
            el.child(
                deferred(
                    anchored()
                        .anchor(Anchor::TopLeft)
                        .offset(point(px(0.), px(32.)))
                        .position_mode(AnchoredPositionMode::Local)
                        .snap_to_window_with_margin(px(8.))
                        .child(panel(theme, definition, on_action)),
                )
                .with_priority(1),
            )
        })
        .into_any_element()
}

fn panel<F>(theme: &Theme, definition: &MenuView, on_action: &F) -> Stateful<Div>
where
    F: Fn(MenuBarAction, &mut Window, &mut App) + Clone + 'static,
{
    let close_handler = on_action.clone();
    let on_out = move |_: &MouseDownEvent, window: &mut Window, cx: &mut App| {
        close_handler(MenuBarAction::Close, window, cx);
    };
    let rows = definition
        .entries
        .iter()
        .enumerate()
        .map(|(index, entry)| match entry {
            MenuEntryView::Separator => separator(theme).into_any_element(),
            MenuEntryView::Item(item) => {
                let key = item.key;
                let select_handler = on_action.clone();
                let on_click = move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                    select_handler(MenuBarAction::Select(key), window, cx);
                };
                item_row(theme, definition.id, index, item, on_click).into_any_element()
            }
        })
        .collect::<Vec<_>>();

    div()
        .id("menu-panel")
        .flex()
        .flex_col()
        .p(theme.layout.menu_padding)
        .min_w(theme.layout.menu_min_width)
        .max_w(theme.layout.menu_max_width)
        .rounded(theme.layout.menu_radius)
        .border_1()
        .border_color(theme.colors.menu_border)
        .bg(theme.colors.menu_bg)
        .shadow(theme.menu_shadow())
        // 挡住标题栏的 Drag 命中区，面板覆盖到标题栏的部分不能被当成拖窗。
        .occlude()
        .on_mouse_down_out(on_out)
        // 面板自身的鼠标按下不向标题栏传播，避免打开菜单时拖窗。
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
        .children(rows)
}

fn item_row(
    theme: &Theme,
    menu_id: &'static str,
    index: usize,
    item: &MenuItemView,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let row = div()
        .id(format!("menu-item-{menu_id}-{index}"))
        .flex()
        .items_center()
        .justify_between()
        .gap_1()
        .h(theme.layout.menu_item_height)
        .px(theme.layout.menu_item_padding)
        .rounded(theme.layout.menu_item_radius)
        .text_size(px(13.))
        .line_height(px(20.))
        .text_color(if item.disabled {
            theme.colors.text_muted
        } else {
            theme.colors.text_base
        })
        // 菜单行点击先于面板处理并阻止传播，不触发拖窗或底层监听。
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(item.label)
        .when_some(item.shortcut.as_ref(), |el, label| {
            el.child(
                div()
                    .text_size(px(11.))
                    .line_height(px(16.))
                    .text_color(theme.colors.text_weak)
                    .child(label.clone()),
            )
        });

    if item.disabled {
        row
    } else {
        row.cursor_pointer()
            .hover(|style| style.bg(theme.colors.menu_item_hover))
            .on_click(on_click)
    }
}

fn separator(theme: &Theme) -> Div {
    div()
        .h(px(0.5))
        .my(theme.layout.menu_padding)
        .mx(px(-4.))
        .bg(theme.colors.menu_separator)
}
