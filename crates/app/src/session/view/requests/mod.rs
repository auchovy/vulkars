// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 会话请求停靠视觉组件：权限、问题、网页搜索与 MCP 征询。
//!
//! 视图数据由调用方投影，点击动作统一通过 [`DockAction`] 交回调用方。

mod dock;
mod elicitation;
mod permission;
mod question;
mod websearch;

use gpui::{AnyElement, App, Entity, FocusHandle, Window, div, prelude::*, px};

use theme::Theme;
use ui::widgets::TextInputState;

use crate::session::Screen;

pub use dock::PermissionReplyView;
pub use elicitation::{ElicitationDockView, ElicitationFieldView};
pub use permission::PermissionDockView;
pub use question::{QuestionDockView, QuestionFieldView, QuestionOptionView};
pub use websearch::{WebSearchDockView, WebSearchOptionView};

/// 问题自定义答案输入框的宿主状态：光标选区、焦点与输入法处理器实体。
pub struct QuestionInput<'a> {
    pub state: &'a TextInputState,
    pub focus: &'a FocusHandle,
    pub entity: Entity<Screen>,
}

/// 当前最优先展示的停靠请求。
pub enum DockView<'a> {
    Permission(PermissionDockView<'a>),
    Question(QuestionDockView<'a>),
    WebSearch(WebSearchDockView<'a>),
    Elicitation(ElicitationDockView<'a>),
}

/// 停靠控件点击动作。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DockAction {
    Permission {
        request_id: String,
        reply: PermissionReplyView,
    },
    QuestionOption {
        field: usize,
        value: String,
    },
    QuestionCustom {
        field: usize,
        on: bool,
    },
    QuestionTab(i32),
    QuestionSubmit,
    QuestionCancel,
    WebSearchSelect(String),
    WebSearchSubmit {
        disable: bool,
    },
}

/// 渲染当前停靠请求；外层容器负责底部留白与居中。
pub fn render<F>(
    theme: &Theme,
    view: &DockView<'_>,
    on_action: F,
    question_input: Option<QuestionInput<'_>>,
) -> AnyElement
where
    F: Fn(DockAction, &mut Window, &mut App) + Clone + 'static,
{
    let card = match view {
        DockView::Permission(view) => permission::render_dock(theme, view, &on_action),
        DockView::Question(view) => question::render_dock(theme, view, &on_action, question_input),
        DockView::WebSearch(view) => websearch::render_dock(theme, view, &on_action),
        DockView::Elicitation(view) => elicitation::render_dock(theme, view),
    };
    div()
        .flex_shrink_0()
        .flex()
        .justify_center()
        .px(px(24.))
        .pb(px(8.))
        .child(card)
        .into_any_element()
}
