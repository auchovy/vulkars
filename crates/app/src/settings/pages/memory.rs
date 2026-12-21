// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 记忆设置分页（对应 `packages/app/src/settings/memory/memory.tsx`）。

use gpui::{AnyElement, Context, IntoElement, prelude::*};

use ui::theme::Theme;

use crate::settings::model::{
    MEMORY_INJECTION_BUDGET_TIERS, MEMORY_LISTING_LIMIT_TIERS, MemoryInjectionMode, MemorySettings,
};
use crate::settings::Screen;

use super::{cycle_button, note, page_body, page_header, row, section};

pub(crate) fn render(screen: &Screen, theme: &Theme, cx: &mut Context<Screen>) -> AnyElement {
    let memory = *screen.memory();
    let defaults = MemorySettings::default();
    let mode = memory.auto_inject;

    let inject = row(
        theme,
        "记忆注入",
        "每次请求前启用哪些检索通道。语义通道需要本机的向量运行时，安装包已内置。",
    )
    .child(cycle_button(
        theme,
        ("settings-memory-inject", 0),
        injection_label(mode),
        move |screen| {
            let next = next_injection_mode(mode);
            screen.edit_memory(|m| m.auto_inject = next);
        },
        cx,
    ));

    let budget = memory.max_injected_chars;
    let budget_label = if budget == defaults.max_injected_chars {
        format!("{budget} 字符（默认）")
    } else {
        format!("{budget} 字符")
    };
    let budget_row = row(
        theme,
        "注入字数上限",
        "每次请求追加的记忆内容块的字符上限。",
    )
    .child(cycle_button(
        theme,
        ("settings-memory-budget", 0),
        budget_label,
        move |screen| {
            let next = next_tier(budget, &MEMORY_INJECTION_BUDGET_TIERS);
            screen.edit_memory(|m| m.max_injected_chars = next);
        },
        cx,
    ));

    let limit = memory.max_entries;
    let limit_label = if limit == defaults.max_entries {
        format!("{limit} 条（默认）")
    } else {
        format!("{limit} 条")
    };
    let limit_row = row(
        theme,
        "列表条数上限",
        "每个作用域的记忆列表最多返回多少条。",
    )
    .child(cycle_button(
        theme,
        ("settings-memory-limit", 0),
        limit_label,
        move |screen| {
            let next = next_tier(limit, &MEMORY_LISTING_LIMIT_TIERS);
            screen.edit_memory(|m| m.max_entries = next);
        },
        cx,
    ));

    page_body(vec![
        page_header(
            theme,
            "记忆",
            "该服务器如何把记忆重新读入请求。改动在下次后端启动后生效。",
        )
        .into_any_element(),
        section(
            theme,
            Some("检索"),
            vec![
                inject.into_any_element(),
                budget_row.into_any_element(),
                limit_row.into_any_element(),
            ],
        )
        .into_any_element(),
        note(
            theme,
            "默认值：精确触发 + 语义匹配、1500 字符、200 条。",
        )
        .into_any_element(),
    ])
    .into_any_element()
}

fn injection_label(mode: MemoryInjectionMode) -> &'static str {
    match mode {
        MemoryInjectionMode::Off => "关闭（仅通过工具检索）",
        MemoryInjectionMode::Trigger => "仅精确触发",
        MemoryInjectionMode::Vector => "精确触发 + 语义匹配",
    }
}

fn next_injection_mode(mode: MemoryInjectionMode) -> MemoryInjectionMode {
    match mode {
        MemoryInjectionMode::Off => MemoryInjectionMode::Trigger,
        MemoryInjectionMode::Trigger => MemoryInjectionMode::Vector,
        MemoryInjectionMode::Vector => MemoryInjectionMode::Off,
    }
}

fn next_tier(current: u32, tiers: &[u32]) -> u32 {
    let next_index = tiers
        .iter()
        .position(|tier| *tier == current)
        .map(|position| (position + 1) % tiers.len())
        .unwrap_or(0);
    tiers.get(next_index).copied().unwrap_or(current)
}
