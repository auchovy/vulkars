// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 标题栏视觉组件：左侧导航头、中间会话标题区与右侧面板标签栏。
//!
//! 左侧段与侧栏连成一体、红绿灯浮在其上；非 macOS 平台嵌入自绘菜单栏。
//! 侧栏开关、重新输出等动作通过回调交给调用方接线。

use gpui::{
    AnyElement, App, ClickEvent, Div, FontWeight, MouseButton, MouseDownEvent, Pixels, Stateful,
    Window, WindowControlArea, div, prelude::*, px,
};

use ui::icons::Icon;
use theme::Theme;
use ui::widgets;

/// 三个 Windows 标题栏按钮共占 138px，每个 46px 宽。
const WINDOW_CONTROLS_WIDTH: f32 = 138.;
const WINDOW_CONTROL_WIDTH: f32 = 46.;
const WINDOW_CONTROL_ICON: f32 = 10.;
/// 工作区标题行的左右内边距。
const SESSION_HEADER_PADDING: f32 = 20.;
/// macOS 红绿灯占位后侧栏开关的固定横坐标，侧栏开合时位置不变。
const SIDEBAR_TOGGLE_INSET: f32 = 88.;
/// 侧栏开关按钮边长与相邻控件间距，与 `widgets::sidebar_toggle` 一致。
const SIDEBAR_TOGGLE_SIZE: f32 = 28.;
const SIDEBAR_CONTROL_GAP: f32 = 8.;

/// 主标题栏视图数据。
pub struct TitlebarView {
    pub sidebar_width: Pixels,
    pub streaming: bool,
    pub maximized: bool,
}

/// 会话页标题栏视图数据。
pub struct SessionTitlebarView<'a> {
    /// 侧栏当前动画宽度，标题栏左段跟随它同步收缩与展开。
    pub sidebar_width: Pixels,
    pub sidebar_open: bool,
    pub title: &'a str,
    pub workspace: Option<&'a str>,
    pub branch: Option<&'a str>,
    pub maximized: bool,
    /// 首页与草稿页没有会话：隐藏会话专属控件、菜单栏与分隔线。
    pub empty: bool,
    /// 只有会话路由显示标题行与视图标签行；其他页面保留 40px 基础条。
    pub session: bool,
}

/// 渲染主标题栏；`menu` 在非 macOS 平台嵌入左侧段。
pub fn render(
    theme: &Theme,
    view: &TitlebarView,
    menu: Option<AnyElement>,
    on_toggle_sidebar: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_restart: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let windows = cfg!(target_os = "windows");
    div()
        .relative()
        .w_full()
        .flex_shrink_0()
        .h(theme.layout.titlebar_height)
        .flex()
        .flex_row()
        .when(windows, |el| {
            el.window_control_area(WindowControlArea::Drag)
        })
        .child(left_segment(
            theme,
            menu,
            view.sidebar_width,
            on_toggle_sidebar,
        ))
        .child(main_segment(theme, view.streaming, on_restart))
        .child(side_segment(theme))
        .when(windows, |el| {
            el.child(window_controls(
                theme,
                view.maximized,
                theme.layout.titlebar_height,
            ))
        })
        .into_any_element()
}

/// 左侧段：红绿灯占位与侧栏开关；Windows 上左起依次是侧栏开关与菜单栏。
fn left_segment(
    theme: &Theme,
    menu: Option<AnyElement>,
    sidebar_width: Pixels,
    on_toggle_sidebar: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Div {
    let macos = cfg!(target_os = "macos");
    div()
        .w(sidebar_width)
        .h_full()
        .flex_shrink_0()
        .flex()
        .items_center()
        .gap_2()
        .pr(px(8.))
        .when(macos, |el| el.justify_end().pl(px(88.)))
        .when(!macos, |el| el.justify_start().pl(px(6.)))
        .bg(theme.colors.sidebar_bg)
        .on_mouse_down(MouseButton::Left, titlebar_mouse_down)
        .child(
            widgets::sidebar_toggle(theme)
                // 交互控件要挡住标题栏的 Drag 命中区，Windows 才会给客户区事件。
                .occlude()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(on_toggle_sidebar),
        )
        .when_some(menu, |el, menu| el.child(menu))
}

/// 中间段属于回答页，承载标题、流式状态与重新输出。
fn main_segment(
    theme: &Theme,
    streaming: bool,
    on_restart: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Div {
    div()
        .flex_1()
        .min_w(px(0.))
        .h_full()
        .flex()
        .items_center()
        .justify_between()
        .px_5()
        .bg(theme.colors.titlebar_bg)
        .border_b_1()
        .border_color(theme.colors.hairline)
        .on_mouse_down(MouseButton::Left, titlebar_mouse_down)
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .text_size(px(14.))
                .font_weight(FontWeight::MEDIUM)
                .child("流式输出界面"),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .child(status_indicator(theme, streaming))
                .child(restart_button(theme, streaming, on_restart)),
        )
}

fn status_indicator(theme: &Theme, streaming: bool) -> Div {
    div()
        .flex()
        .items_center()
        .gap_1p5()
        .child(div().size(px(6.)).rounded_full().bg(if streaming {
            theme.colors.accent
        } else {
            theme.colors.success
        }))
        .child(
            div()
                .text_size(px(12.))
                .text_color(theme.colors.text_secondary)
                .child(if streaming {
                    "输出中…"
                } else {
                    "已完成"
                }),
        )
}

fn restart_button(
    theme: &Theme,
    streaming: bool,
    on_restart: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    div()
        .id("restart")
        .flex()
        .items_center()
        .h(px(28.))
        .px_3()
        .rounded_md()
        .border_1()
        .border_color(theme.colors.hairline)
        .bg(theme.colors.raised_bg)
        .text_size(px(12.))
        .text_color(theme.colors.text_base)
        // 交互控件要挡住标题栏的 Drag 命中区，Windows 才会给客户区事件。
        .occlude()
        // 不让标题栏的拖窗处理吞掉按钮点击。
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .when(!streaming, move |el| {
            el.cursor_pointer()
                .hover(|style| style.bg(theme.colors.active_bg))
                .on_click(on_restart)
        })
        .when(streaming, |el| el.opacity(0.4))
        .child("重新输出")
}

/// 右侧段是侧面板的标签栏。
fn side_segment(theme: &Theme) -> Div {
    let windows = cfg!(target_os = "windows");
    div()
        .w(theme.layout.side_panel_width)
        .h_full()
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_between()
        .px_4()
        // Windows 右上角留给系统窗口按钮，避免盖住标签和关闭符号。
        .when(windows, |el| el.pr(px(WINDOW_CONTROLS_WIDTH)))
        .bg(theme.colors.main_bg)
        .border_l_1()
        .border_color(theme.colors.hairline)
        .on_mouse_down(MouseButton::Left, titlebar_mouse_down)
        .child(
            div()
                .flex()
                .items_center()
                .gap_1()
                .child(widgets::tab_chip(theme, "文件", true))
                .child(widgets::tab_chip(theme, "预览", false))
                .child(widgets::tab_chip(theme, "终端", false)),
        )
        .when(!windows, |el| {
            el.child(
                div()
                    .text_size(px(14.))
                    .text_color(theme.colors.text_muted)
                    .child("✕"),
            )
        })
}

/// 会话页标题栏：左侧段高 48px（导航列的头），右侧段高 74px 并向下
/// 溢出 26px 盖住工作区顶部，承载 44px 标题行 + 4px 间隔 + 26px 视图
/// 标签行，底部 0.5px 分隔线。
///
/// 非会话路由只保留 40px 基础条：首页与草稿页不显示导航与分隔线，模块页
/// 显示导航与底部分隔线，不再渲染会话标题行与视图标签行。
///
/// 左侧栏折叠后左侧段宽度归零，侧栏开关与自绘菜单栏移到工作区标题行的
/// 前导位置，保证用户仍能重新展开侧栏。
///
/// macOS 上侧栏开关固定在红绿灯右侧的横坐标，标题栏左段只作为侧栏面板的
/// 顶部背景，随侧栏宽度动画同步收缩；下方侧栏的分割线因此从窗口顶部连续
/// 延伸到底部。`view.sidebar_width` 是侧栏的当前动画宽度。
pub fn render_session(
    theme: &Theme,
    view: &SessionTitlebarView<'_>,
    menu: Option<AnyElement>,
    on_toggle_sidebar: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_review: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    if cfg!(target_os = "windows") {
        return render_session_windows(theme, view, menu, on_toggle_sidebar);
    }
    let macos = cfg!(target_os = "macos");
    // macOS 使用系统菜单栏；空态（首页与草稿）也不显示自绘菜单栏。
    let menu = if macos || view.empty { None } else { menu };
    let (sidebar_head, leading, fixed_toggle): (Option<Div>, Option<Div>, Option<Div>) =
        if macos {
            let head = sidebar_backdrop(theme, view.sidebar_width);
            let leading = (!view.empty).then(|| {
                div()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap(px(SIDEBAR_CONTROL_GAP))
                    .when(view.session, |el| el.pb(px(4.)))
                    .pl(sidebar_leading_inset(view.sidebar_width))
                    .child(nav_controls(theme))
            });
            let toggle = div()
                .absolute()
                .top(px(0.))
                .left(px(SIDEBAR_TOGGLE_INSET))
                .h(theme.layout.titlebar_base_height)
                .flex()
                .items_center()
                .child(sidebar_toggle_button(theme, on_toggle_sidebar));
            (Some(head), leading, Some(toggle))
        } else {
            let (head, leading) = if view.sidebar_open {
                (
                    Some(sidebar_head(
                        theme,
                        macos,
                        menu,
                        view.sidebar_width,
                        on_toggle_sidebar,
                    )),
                    (!view.empty).then(|| {
                        div()
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .gap(px(SIDEBAR_CONTROL_GAP))
                            .when(view.session, |el| el.pb(px(4.)))
                            .child(nav_controls(theme))
                    }),
                )
            } else {
                (
                    None,
                    Some(
                        div()
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .gap(px(SIDEBAR_CONTROL_GAP))
                            .when(view.session, |el| el.pb(px(4.)))
                            .child(sidebar_toggle_button(theme, on_toggle_sidebar))
                            .when_some(menu, |el, menu| el.child(menu))
                            .when(!view.empty, |el| el.child(nav_controls(theme))),
                    ),
                )
            };
            (head, leading, None)
        };
    let windows = cfg!(target_os = "windows");
    div()
        .relative()
        .w_full()
        .h(theme.layout.titlebar_base_height)
        .flex_shrink_0()
        .flex()
        .flex_row()
        .items_start()
        .when(windows, |el| {
            el.window_control_area(WindowControlArea::Drag)
        })
        .when_some(sidebar_head, |el, head| el.child(head))
        .child(session_main_segment(theme, view, leading, on_review))
        .when(windows, |el| {
            el.child(window_controls(
                theme,
                view.maximized,
                theme.layout.titlebar_base_height,
            ))
        })
        .when_some(fixed_toggle, |el, toggle| el.child(toggle))
        .into_any_element()
}

/// macOS 标题栏左段：侧栏面板的顶部背景，宽度随侧栏开合动画同步变化。
fn sidebar_backdrop(theme: &Theme, sidebar_width: Pixels) -> Div {
    div()
        .w(sidebar_width)
        .h(theme.layout.titlebar_base_height)
        .flex_shrink_0()
        .bg(theme.colors.sidebar_bg)
        .when(sidebar_width > px(0.5), |el| {
            el.border_r_1().border_color(theme.colors.hairline)
        })
        .on_mouse_down(MouseButton::Left, titlebar_mouse_down)
}

/// 折叠与展开过程中，导航按钮停在侧栏开关右侧的固定位置。
fn sidebar_leading_inset(sidebar_width: Pixels) -> Pixels {
    let toggle_slot = SIDEBAR_TOGGLE_SIZE + SIDEBAR_CONTROL_GAP;
    let inset = SIDEBAR_TOGGLE_INSET + toggle_slot
        - SESSION_HEADER_PADDING
        - sidebar_width.as_f32();
    px(inset.max(0.))
}

/// 会话视图标签行的左内边距：macOS 侧栏折叠后标签停在侧栏开关左缘。
fn session_tabs_padding(sidebar_width: Pixels) -> Pixels {
    if cfg!(target_os = "macos") {
        let inset = SIDEBAR_TOGGLE_INSET - sidebar_width.as_f32();
        px(SESSION_HEADER_PADDING.max(inset))
    } else {
        px(SESSION_HEADER_PADDING)
    }
}

/// Windows 标题栏：40px caption strip 通栏铺 `sidebar_bg`。
///
/// 左侧段与侧栏同宽同色，承载侧栏开关与自绘菜单栏；主段在 Windows 上
/// 只保留空条，侧栏折叠时在左端显示开关与菜单栏。会话的标题、工作区
/// 徽章与视图标签已下移到工作区面板头部，系统按钮仍由 `window_controls`
/// 覆盖在右上角 138px 区域。
fn render_session_windows(
    theme: &Theme,
    view: &SessionTitlebarView<'_>,
    menu: Option<AnyElement>,
    on_toggle_sidebar: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    // 空态（首页与草稿）隐藏菜单栏，只保留侧栏开关。
    let menu = if view.empty { None } else { menu };
    let (left, main_leading) = if view.sidebar_open {
        let head = div()
            .relative()
            .w(view.sidebar_width)
            .h(theme.layout.titlebar_base_height)
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap(px(8.))
            .overflow_hidden()
            // Electron Windows 标题栏左段的前导留白 6px。
            .pl(px(6.))
            .pr(px(8.))
            .bg(theme.colors.sidebar_bg)
            .on_mouse_down(MouseButton::Left, titlebar_mouse_down)
            .child(sidebar_toggle_button(theme, on_toggle_sidebar))
            .when_some(menu, |el, menu| el.child(menu));
        (Some(head), None)
    } else {
        let controls = div()
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap(px(12.))
            .child(sidebar_toggle_button(theme, on_toggle_sidebar))
            .when_some(menu, |el, menu| el.child(menu));
        (None, Some(controls))
    };
    div()
        .relative()
        .w_full()
        .h(theme.layout.titlebar_base_height)
        .flex_shrink_0()
        .flex()
        .flex_row()
        .items_center()
        .window_control_area(WindowControlArea::Drag)
        .when_some(left, |el, left| el.child(left))
        .child(
            div()
                .relative()
                .flex_1()
                .min_w(px(0.))
                .h(theme.layout.titlebar_base_height)
                .flex_shrink_0()
                .flex()
                .items_center()
                .when(!view.sidebar_open, |el| el.pl(px(6.)))
                .bg(theme.colors.sidebar_bg)
                .on_mouse_down(MouseButton::Left, titlebar_mouse_down)
                .when_some(main_leading, |el, leading| el.child(leading)),
        )
        .child(window_controls(
            theme,
            view.maximized,
            theme.layout.titlebar_base_height,
        ))
        .into_any_element()
}

/// 标题栏拖拽区的左键处理：双击执行平台默认的标题栏双击动作，单击开始拖动窗口。
///
/// macOS 自绘标题栏走客户区事件，AppKit 不会替我们响应双击缩放；Windows 的
/// 非客户区命中（`WindowControlArea::Drag`）已把双击交给 `DefWindowProc`，
/// 这里不能再翻转一次最大化状态。
fn titlebar_mouse_down(event: &MouseDownEvent, window: &mut Window, _: &mut App) {
    if event.click_count == 2 {
        #[cfg(target_os = "macos")]
        window.titlebar_double_click();
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        window.zoom_window();
        return;
    }
    window.start_window_move();
}

fn sidebar_toggle_button(
    theme: &Theme,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    widgets::sidebar_toggle(theme)
        // 交互控件要挡住标题栏的 Drag 命中区，Windows 才会给客户区事件。
        .occlude()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(on_click)
}

fn sidebar_head(
    theme: &Theme,
    macos: bool,
    menu: Option<AnyElement>,
    sidebar_width: Pixels,
    on_toggle_sidebar: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Div {
    div()
        .relative()
        .w(sidebar_width)
        .h(theme.layout.titlebar_base_height)
        .flex_shrink_0()
        .flex()
        .items_center()
        .gap(px(8.))
        .pr(px(8.))
        .when(macos, |el| {
            el.justify_start().pl(px(SIDEBAR_TOGGLE_INSET))
        })
        .when(!macos, |el| el.justify_start().pl(px(SESSION_HEADER_PADDING)))
        .bg(theme.colors.sidebar_bg)
        .on_mouse_down(MouseButton::Left, titlebar_mouse_down)
        .child(sidebar_toggle_button(theme, on_toggle_sidebar))
        .when_some(menu, |el, menu| el.child(menu))
        .child(
            div()
                .absolute()
                .top(px(0.))
                .right(px(0.))
                .w(px(0.5))
                .h(theme.layout.titlebar_base_height)
                .bg(theme.colors.hairline),
        )
}

fn nav_controls(theme: &Theme) -> Div {
    div()
        .flex_shrink_0()
        .flex()
        .items_center()
        .gap(px(2.))
        .child(history_button(theme, Icon::NewOutlineArrowLeft))
        .child(history_button(theme, Icon::NewOutlineArrowRight))
}

fn session_main_segment(
    theme: &Theme,
    view: &SessionTitlebarView<'_>,
    leading: Option<Div>,
    on_review: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Div {
    if !view.session {
        return div()
            .relative()
            .flex_1()
            .min_w(px(0.))
            .h(theme.layout.titlebar_base_height)
            .flex_shrink_0()
            .flex()
            .items_center()
            .px(px(SESSION_HEADER_PADDING))
            .bg(theme.colors.main_bg)
            .when_some(leading, |el, leading| el.child(leading))
            .on_mouse_down(MouseButton::Left, titlebar_mouse_down)
            .when(!view.empty, |el| {
                el.child(
                    div()
                        .absolute()
                        .bottom(px(0.))
                        .left(px(0.))
                        .right(px(0.))
                        .h(px(0.5))
                        .bg(theme.colors.divider),
                )
            });
    }
    div()
        .relative()
        .flex_1()
        .min_w(px(0.))
        .h(theme.layout.titlebar_session_height)
        .flex_shrink_0()
        .flex()
        .flex_col()
        .bg(theme.colors.main_bg)
        .on_mouse_down(MouseButton::Left, titlebar_mouse_down)
        .child(
            div()
                .h(px(44.))
                .w_full()
                .flex_shrink_0()
                .flex()
                .items_center()
                .px(px(20.))
                // Windows 右上角留给系统窗口按钮，避免盖住右侧操作按钮。
                .when(cfg!(target_os = "windows"), |el| {
                    el.pr(px(WINDOW_CONTROLS_WIDTH + 20.))
                })
                .when_some(leading, |el, leading| el.child(leading))
                .child(
                    div()
                        .ml(px(8.))
                        .min_w(px(0.))
                        .flex_1()
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .child(
                            div()
                                .min_w(px(0.))
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .text_size(px(14.))
                                .line_height(px(20.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(theme.colors.text_main)
                                .child(view.title.to_owned()),
                        )
                        .when_some(view.workspace, |el, workspace| {
                            el.child(workspace_badge(theme, workspace, view.branch))
                        }),
                )
                .child(review_button(theme, on_review)),
        )
        .child(
            div()
                .mt(px(4.))
                .h(theme.layout.titlebar_views_height)
                .w_full()
                .flex_shrink_0()
                .flex()
                .items_center()
                .gap(px(20.))
                .pl(session_tabs_padding(view.sidebar_width))
                .pr(px(SESSION_HEADER_PADDING))
                .child(session_tab(theme, "对话", true))
                .child(session_tab(theme, "上下文", false)),
        )
        .child(
            div()
                .absolute()
                .bottom(px(0.))
                .left(px(0.))
                .right(px(0.))
                .h(px(0.5))
                .bg(theme.colors.divider),
        )
}

pub(crate) fn history_button(theme: &Theme, icon: Icon) -> Div {
    div()
        .size(px(28.))
        .flex_shrink_0()
        .rounded(px(8.))
        .flex()
        .items_center()
        .justify_center()
        .opacity(0.4)
        .child(icon.view(14., theme.colors.icon_secondary))
}

pub(crate) fn review_button(
    theme: &Theme,
    on_review: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    div()
        .id("review-toggle")
        .size(px(28.))
        .flex_shrink_0()
        .rounded(px(8.))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(|style| style.bg(theme.colors.hover_bg))
        // 交互控件要挡住标题栏的 Drag 命中区，Windows 才会给客户区事件。
        .occlude()
        // 不让标题栏的拖窗处理吞掉按钮点击。
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(on_review)
        .child(Icon::LayoutRight.view(14., theme.colors.icon_secondary))
}

/// Windows 系统标题栏按钮：不绑定点击事件，命中测试交给平台原生处理。
fn window_controls(theme: &Theme, maximized: bool, height: Pixels) -> Div {
    let maximize_icon = if maximized {
        Icon::WindowRestore
    } else {
        Icon::WindowMaximize
    };
    div()
        .absolute()
        .top(px(0.))
        .right(px(0.))
        .h(height)
        .flex()
        .flex_row()
        .child(window_control_button(
            theme,
            "window-minimize",
            WindowControlArea::Min,
            Icon::WindowMinimize,
        ))
        .child(window_control_button(
            theme,
            "window-maximize",
            WindowControlArea::Max,
            maximize_icon,
        ))
        .child(window_control_button(
            theme,
            "window-close",
            WindowControlArea::Close,
            Icon::WindowClose,
        ))
}

fn window_control_button(
    theme: &Theme,
    id: &'static str,
    area: WindowControlArea,
    icon: Icon,
) -> Stateful<Div> {
    div()
        .id(id)
        .w(px(WINDOW_CONTROL_WIDTH))
        .h_full()
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        // 挡住标题栏的 Drag 命中区，让 Windows 命中测试落到按钮本身。
        .occlude()
        .window_control_area(area)
        .hover(|style| style.bg(theme.colors.overlay_hover))
        .active(|style| style.bg(theme.colors.overlay_pressed))
        .child(icon.view(WINDOW_CONTROL_ICON, theme.colors.icon_primary))
}

pub(crate) fn workspace_badge(theme: &Theme, workspace: &str, branch: Option<&str>) -> Div {
    div()
        .h(px(22.))
        .max_w(px(360.))
        .flex_shrink_0()
        .px(px(8.))
        .flex()
        .items_center()
        .gap(px(4.))
        .rounded(px(8.))
        .bg(theme.colors.hover_bg)
        .text_size(px(13.))
        .line_height(px(18.))
        .text_color(theme.colors.menu_bar_text)
        .child(Icon::NewMonitor.view(12., theme.colors.menu_bar_text))
        .child(
            div()
                .min_w(px(0.))
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(workspace.to_owned()),
        )
        .when_some(branch, |el, branch| {
            el.child(div().w(px(1.)).h(px(10.)).bg(theme.colors.divider))
                .child(Icon::Branch.view(12., theme.colors.menu_bar_text))
                .child(
                    div()
                        .min_w(px(0.))
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(branch.to_owned()),
                )
        })
}

pub(crate) fn session_tab(theme: &Theme, label: &'static str, active: bool) -> Div {
    div()
        .relative()
        .h_full()
        .flex()
        .items_center()
        .text_size(px(13.))
        .line_height(px(20.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(if active {
            theme.colors.text_main
        } else {
            theme.colors.text_tertiary
        })
        .child(label)
        .when(active, |el| {
            el.child(
                div()
                    .absolute()
                    .bottom(px(0.))
                    .left(px(0.))
                    .right(px(0.))
                    .h(px(2.))
                    .bg(theme.colors.text_main),
            )
        })
}
