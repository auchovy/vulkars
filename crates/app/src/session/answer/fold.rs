// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 回答页的折叠块、运行头、过程分组与重复步骤行。

use std::rc::Rc;

use gpui::{AnyElement, App, ClickEvent, Div, Rgba, SharedString, Window, div, prelude::*, px};
use timeline::message::ToolState;
use timeline::types::{
    GroupItem, NodePayload, ProcessActivity, TimelineChild, TimelineGroup, TimelineNode,
    TimelineTurn, TurnStatus,
};
use ui::icons::Icon;
use ui::widgets::{SpinnerState, hairline};

use super::labels::{self, FoldState};
use super::scroll::capped_scroll;
use super::tree::tree;
use super::{Ctx, flow_icon, payload, spinner_slot};

/// 一行可展开内容的构造参数。
pub(crate) struct Disclosure {
    /// 行键，用于生成跨帧稳定的 GPUI 元素 id。
    pub id: String,
    pub title: String,
    pub title_color: Option<Rgba>,
    pub summary: Option<String>,
    pub summary_danger: bool,
    pub expanded: bool,
    pub leading: AnyElement,
    pub on_toggle: Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>,
    pub children: Option<AnyElement>,
}

/// 步骤行左侧图标槽：常态显示活动图标，悬停时切换为展开状态的箭头。
fn leading_slot(
    group: SharedString,
    icon: AnyElement,
    open: bool,
    color: Rgba,
    scale: f32,
) -> Div {
    let chevron = if open {
        Icon::NewChevronDown
    } else {
        Icon::NewChevronRight
    };
    div()
        .relative()
        .flex()
        .h(px(24. * scale))
        .w(px(18. * scale))
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .child(
            div()
                .id(SharedString::from(format!("{group}:icon")))
                .flex()
                .items_center()
                .justify_center()
                .group_hover(group.clone(), |style| style.opacity(0.0))
                .child(icon),
        )
        .child(
            div()
                .id(SharedString::from(format!("{group}:chevron")))
                .absolute()
                .top(px(0.))
                .left(px(0.))
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .opacity(0.0)
                .group_hover(group, |style| style.opacity(1.0))
                .child(chevron.view(18. * scale, color)),
        )
}

/// 通用折叠行：点击标题切换展开，展开时渲染正文。
pub(crate) fn disclosure_row(ctx: &Ctx, d: Disclosure) -> Div {
    let colors = ctx.theme.colors;
    let scale = ctx.theme.typography.body_scale();
    let toggle = d.on_toggle.clone();
    let group = SharedString::from(format!("disclosure-row:{}", d.id));
    let leading = leading_slot(
        group.clone(),
        d.leading,
        d.expanded,
        colors.answer_ink_secondary,
        scale,
    );
    let mut row = div()
        .id(SharedString::from(format!("disclosure:{}", d.id)))
        .group(group)
        .flex()
        .min_w(px(0.))
        .items_center()
        .gap(px(6.))
        .text_size(px(14. * scale))
        .line_height(px(24. * scale))
        .text_color(colors.answer_ink_secondary)
        .cursor_pointer()
        .hover(|style| style.opacity(0.8))
        .on_click(move |ev, window, cx| toggle(ev, window, cx))
        .child(leading)
        .child(
            div()
                .flex()
                .h(px(24. * scale))
                .min_w(px(0.))
                .items_center()
                .overflow_hidden()
                .child(
                    div()
                        .min_w(px(0.))
                        .flex_shrink(1.0)
                        .truncate()
                        .text_color(d.title_color.unwrap_or(colors.answer_ink_secondary))
                        .child(d.title),
                ),
        );
    if let Some(summary) = d.summary.filter(|s| !s.is_empty()) {
        row = row.child(
            div()
                .flex()
                .min_w(px(0.))
                .flex_1()
                .overflow_hidden()
                .truncate()
                .text_size(px(14. * scale))
                .line_height(px(24. * scale))
                .text_color(if d.summary_danger {
                    colors.danger
                } else {
                    colors.answer_ink_secondary
                })
                .child(format!("{}{summary}", labels::SEPARATOR)),
        );
    }
    let mut outer = div().flex().flex_col().min_w(px(0.)).child(row);
    if d.expanded {
        if let Some(children) = d.children {
            outer = outer.child(children);
        }
    }
    outer
}

/// 渲染一轮中的一段过程块。
pub(crate) fn render_fold(
    ctx: &Ctx,
    entry_key: &str,
    turn: &TimelineTurn,
    stretch: &[TimelineChild],
    closing: bool,
    open: bool,
) -> Div {
    let expandable = turn.status == TurnStatus::Closed || turn.answering;
    let open = if expandable { open } else { true };
    let state = if closing {
        labels::fold_state(turn.status)
    } else {
        FoldState::Worked
    };
    let elapsed_ms = if closing && turn.status == TurnStatus::Open {
        turn.started_at.map(|started| (ctx.now_ms - started).max(0))
    } else {
        turn.elapsed_ms
    };
    let opening_thought = |group: &TimelineGroup| {
        let mut thought = false;
        for key in &group.members {
            let kind = ctx.snapshot.nodes.get(key).map(|node| &node.payload);
            match kind {
                Some(NodePayload::Reasoning { .. }) => thought = true,
                Some(NodePayload::Notice { .. }) | Some(NodePayload::Context { .. }) => {}
                Some(_) => return false,
                None => return false,
            }
        }
        thought
    };

    let mut section = div().flex().flex_col().min_w(px(0.));
    if closing && turn.status == TurnStatus::Open && !turn.answering {
        let state = if has_output(ctx, stretch) {
            SpinnerState::Working
        } else {
            SpinnerState::Loading
        };
        section = section.child(running_status(ctx, entry_key, elapsed_ms, state));
    }
    if !closing || turn.status != TurnStatus::Open || turn.answering {
        let toggle = Some(ctx.toggle_fold(entry_key));
        let header_elapsed = if closing { elapsed_ms } else { None };
        section = section.child(run_header(
            ctx,
            entry_key,
            state,
            header_elapsed,
            expandable,
            open,
            toggle,
        ));
    }
    if open {
        let mut body = Vec::new();
        for child in stretch {
            match child {
                TimelineChild::Node { key } => {
                    if let Some(node) = ctx.snapshot.nodes.get(key) {
                        body.push(payload::node_row(
                            ctx,
                            node,
                            turn.status == TurnStatus::Open,
                            false,
                            false,
                        ));
                    }
                }
                TimelineChild::Group { key } => {
                    let Some(group) = ctx.snapshot.groups.get(key) else {
                        continue;
                    };
                    let solo = group.items.len() == 1
                        && matches!(group.items[0], GroupItem::Row { .. })
                        && group.title.is_none();
                    let leading_thought = opening_thought(group);
                    if solo {
                        body.push(group_item_row(
                            ctx,
                            &group.items[0],
                            !group.closed,
                            leading_thought,
                        ));
                    } else {
                        let prop_open = ctx.open_groups.get(&group.key).copied();
                        body.push(
                            group_seat(ctx, group, leading_thought, prop_open).into_any_element(),
                        );
                    }
                }
            }
        }
        if !body.is_empty() {
            section = section.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .pt(px(8.))
                    .children(body),
            );
        }
    }
    if let Some(reply) = stretch_reply(ctx, stretch, turn.answer.as_deref(), open) {
        section = section.child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.))
                .pt(px(8.))
                .child(payload::node_row(ctx, reply, false, false, false)),
        );
    }
    section
}

/// 折叠块收起时仍让它自己的最后一条回复可见。
fn stretch_reply<'a>(
    ctx: &'a Ctx,
    stretch: &[TimelineChild],
    answer: Option<&str>,
    open: bool,
) -> Option<&'a TimelineNode> {
    if open {
        return None;
    }
    if let Some(answer) = answer {
        if stretch
            .iter()
            .any(|child| matches!(child, TimelineChild::Node { key } if key == answer))
        {
            return None;
        }
    }
    let mut reply = None;
    for child in stretch {
        let TimelineChild::Node { key } = child else {
            continue;
        };
        if let Some(node) = ctx.snapshot.nodes.get(key) {
            if matches!(node.payload, NodePayload::Assistant { .. }) && !node.is_hidden() {
                reply = Some(node);
            }
        }
    }
    reply.map(|node| &**node)
}

/// 这一段过程里是否已经出现模型输出（思考、工具或正文）。
fn has_output(ctx: &Ctx, stretch: &[TimelineChild]) -> bool {
    stretch.iter().any(|child| match child {
        TimelineChild::Node { key } => is_output(ctx, key),
        TimelineChild::Group { key } => ctx
            .snapshot
            .groups
            .get(key)
            .is_some_and(|group| group.members.iter().any(|key| is_output(ctx, key))),
    })
}

fn is_output(ctx: &Ctx, key: &str) -> bool {
    matches!(
        ctx.snapshot.nodes.get(key).map(|node| &node.payload),
        Some(
            NodePayload::Reasoning { .. }
                | NodePayload::Tool { .. }
                | NodePayload::Assistant { .. }
        )
    )
}

/// 运行中的状态行。
fn running_status(ctx: &Ctx, entry_key: &str, elapsed_ms: Option<i64>, state: SpinnerState) -> Div {
    let colors = ctx.theme.colors;
    let scale = ctx.theme.typography.body_scale();
    let mut row = div()
        .flex()
        .h(px(24. * scale))
        .min_w(px(0.))
        .items_center()
        .gap(px(6.))
        .text_size(px(14. * scale))
        .line_height(px(24. * scale))
        .text_color(colors.answer_ink_secondary)
        .child(spinner_slot(
            ctx.theme,
            colors.answer_ink_secondary,
            state,
            &format!("running:{entry_key}"),
        ))
        .child(div().flex_shrink_0().child(labels::WORKING_PREFIX));
    if let Some(ms) = elapsed_ms.filter(|ms| *ms >= 1000) {
        row = row.child(div().flex_shrink_0().child(labels::duration_text(ms)));
    }
    row = row.child(div().flex_shrink_0().child(labels::DEEP_DIVING_ELLIPSIS));
    div()
        .relative()
        .flex()
        .flex_col()
        .items_start()
        .justify_center()
        .w_full()
        .min_w(px(0.))
        .min_h(px(33.))
        .pb(px(8.))
        .child(row)
        .child(
            hairline(colors.border_muted)
                .absolute()
                .left(px(0.))
                .bottom(px(0.)),
        )
}

/// 已结束或等待回答的轮次头部：状态、耗时与展开箭头。
fn run_header(
    ctx: &Ctx,
    entry_key: &str,
    state: FoldState,
    elapsed_ms: Option<i64>,
    expandable: bool,
    open: bool,
    on_toggle: Option<Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>>,
) -> Div {
    let colors = ctx.theme.colors;
    let scale = ctx.theme.typography.body_scale();
    let show_duration = matches!(state, FoldState::Working | FoldState::Worked);
    let timed = elapsed_ms.is_some_and(|ms| ms >= 1000);
    let label = match state {
        FoldState::Stopped => labels::STOPPED,
        FoldState::Failed => labels::FAILED,
        FoldState::Working => {
            if timed {
                labels::WORKING_PREFIX
            } else {
                labels::WORKING
            }
        }
        FoldState::Worked => {
            if timed {
                labels::WORKED_PREFIX
            } else {
                labels::WORKED
            }
        }
    };
    let mut row = div()
        .id(SharedString::from(format!("run-header:{entry_key}")))
        .relative()
        .flex()
        .min_h(px(33.))
        .w_full()
        .min_w(px(0.))
        .items_center()
        .gap(px(6.))
        .pb(px(8.))
        .text_size(px(14. * scale))
        .line_height(px(20. * scale))
        .text_color(colors.answer_ink_tertiary)
        .child(div().min_w(px(0.)).truncate().child(label));
    if show_duration {
        if let Some(ms) = elapsed_ms.filter(|ms| *ms >= 1000) {
            row = row.child(div().flex_shrink_0().child(labels::duration_text(ms)));
        }
    }
    if expandable {
        let chevron = if open {
            Icon::NewChevronDown
        } else {
            Icon::NewChevronRight
        };
        row = row
            .cursor_pointer()
            .hover(|style| style.opacity(0.8))
            .child(
                div()
                    .flex_shrink_0()
                    .child(chevron.view(16. * scale, colors.answer_ink_tertiary)),
            );
        if let Some(toggle) = on_toggle {
            row = row.on_click(move |ev, window, cx| toggle(ev, window, cx));
        }
    }
    div().flex().flex_col().w_full().min_w(px(0.)).child(
        row.child(
            hairline(colors.border_strong)
                .absolute()
                .left(px(0.))
                .bottom(px(0.)),
        ),
    )
}

/// 过程分组的标题与展开后的正文。
fn group_seat(
    ctx: &Ctx,
    group: &TimelineGroup,
    leading_thought: bool,
    prop_open: Option<bool>,
) -> Div {
    let colors = ctx.theme.colors;
    let scale = ctx.theme.typography.body_scale();
    let live = !group.closed;
    let reader_opened = group.members.iter().any(|key| ctx.open_rows.contains(key))
        || group.items.iter().any(|item| match item {
            GroupItem::Repeat { key, .. } => ctx.open_rows.contains(key),
            GroupItem::Row { .. } => false,
        });
    let open = prop_open.unwrap_or(reader_opened);
    let activity = group
        .running
        .or_else(|| group.counts.first().map(|item| item.kind))
        .unwrap_or(ProcessActivity::Thinking);
    let icon_name: &str = if leading_thought || (live && activity == ProcessActivity::Thinking) {
        "answer-thinking"
    } else if let Some(declared) = group
        .icon
        .as_deref()
        .filter(|name| Icon::from_name(name).is_some())
    {
        declared
    } else {
        labels::activity_icon(activity)
    };
    let title = if let Some(title) = group.title.as_ref().filter(|title| !title.is_empty()) {
        title.clone()
    } else if leading_thought {
        (if live {
            labels::STEP_FIRST_REQUEST_LIVE
        } else {
            labels::STEP_FIRST_REQUEST_DONE
        })
        .to_string()
    } else if let Some(own) = group
        .single
        .as_ref()
        .filter(|_| group.lead.is_some())
        .and_then(|_| group.lead.as_ref())
        .and_then(|lead| labels::tool_title(lead, !live))
    {
        own.to_string()
    } else if live {
        labels::live_title(group)
    } else {
        labels::process_title(group)
    };
    let toggle = ctx.toggle_group(&group.key, !open);
    let heading_group = SharedString::from(format!("group-heading:{}", group.key));
    let heading = div()
        .id(SharedString::from(format!("group-heading:{}", group.key)))
        .group(heading_group.clone())
        .flex()
        .w_full()
        .min_w(px(0.))
        .items_center()
        .gap(px(6.))
        .text_size(px(14. * scale))
        .line_height(px(24. * scale))
        .text_color(colors.answer_ink_tertiary)
        .cursor_pointer()
        .hover(|style| style.opacity(0.8))
        .on_click(move |ev, window, cx| toggle(ev, window, cx))
        .child(leading_slot(
            heading_group,
            flow_icon(ctx.theme, icon_name, colors.answer_ink_tertiary),
            open,
            colors.answer_ink_tertiary,
            scale,
        ))
        .child(
            div()
                .flex()
                .h(px(24. * scale))
                .min_w(px(0.))
                .flex_1()
                .items_center()
                .overflow_hidden()
                .child(div().min_w(px(0.)).truncate().child(title)),
        );
    let mut section = div().flex().flex_col().min_w(px(0.)).child(heading);
    if open {
        let items: Vec<AnyElement> = group
            .items
            .iter()
            .map(|item| group_item_row(ctx, item, live, false))
            .collect();
        let cap = if ctx.viewport_height > 0.0 {
            (ctx.viewport_height * 0.5).min(420.0)
        } else {
            420.0
        };
        section = section.child(capped_scroll(
            ctx,
            &format!("group-body:{}", group.key),
            cap,
            20.0,
            colors.main_bg,
            tree(items, 16.0, colors.answer_guide).pt(px(4.)),
        ));
    }
    section
}

fn group_item_row(ctx: &Ctx, item: &GroupItem, live: bool, leading_thought: bool) -> AnyElement {
    match item {
        GroupItem::Row { key } => match ctx.snapshot.nodes.get(key) {
            Some(node) => payload::node_row(ctx, node, live, false, leading_thought),
            None => div().into_any_element(),
        },
        GroupItem::Repeat {
            key,
            activity,
            members,
        } => repeat_row(ctx, key, *activity, members, live),
    }
}

fn repeat_state(members: &[String], ctx: &Ctx) -> &'static str {
    let mut error = false;
    let mut running = false;
    for key in members {
        let Some(NodePayload::Tool { tool }) =
            ctx.snapshot.nodes.get(key).map(|node| &node.payload)
        else {
            continue;
        };
        if matches!(tool.state, ToolState::Error { .. }) {
            error = true;
        }
        if matches!(
            tool.state,
            ToolState::Running { .. } | ToolState::Streaming { .. }
        ) {
            running = true;
        }
    }
    if error {
        "error"
    } else if running {
        "running"
    } else {
        "ok"
    }
}

fn repeat_row(
    ctx: &Ctx,
    key: &str,
    activity: ProcessActivity,
    members: &[String],
    live: bool,
) -> AnyElement {
    let colors = ctx.theme.colors;
    let expanded = ctx.open_rows.contains(key);
    let first = members
        .first()
        .and_then(|member| ctx.snapshot.nodes.get(member));
    let leading = match first.map(|node| &node.payload) {
        Some(NodePayload::Tool { tool }) => {
            let declared = timeline::tool::tool_mark(tool);
            let name = if Icon::from_name(&declared).is_some() {
                declared.as_str()
            } else {
                labels::activity_icon(activity)
            };
            flow_icon(ctx.theme, name, colors.answer_ink_secondary)
        }
        _ => flow_icon(
            ctx.theme,
            labels::activity_icon(activity),
            colors.answer_ink_secondary,
        ),
    };
    let count = format!("×{}", members.len());
    let summary = match labels::repeat_summary(first.map(|node| &**node)) {
        Some(detail) => format!("{detail} {count}"),
        None => count,
    };
    let state = repeat_state(members, ctx);
    let children = expanded.then(|| {
        let children: Vec<AnyElement> = members
            .iter()
            .filter_map(|member| ctx.snapshot.nodes.get(member))
            .map(|node| payload::node_row(ctx, node, live, false, false))
            .collect();
        tree(children, 20.0, colors.answer_guide).into_any_element()
    });
    disclosure_row(
        ctx,
        Disclosure {
            id: key.to_string(),
            title: labels::repeat_label(first.map(|node| &**node)),
            title_color: None,
            summary: Some(summary),
            summary_danger: state == "error",
            expanded,
            leading,
            on_toggle: ctx.toggle_row(key),
            children,
        },
    )
    .into_any_element()
}
