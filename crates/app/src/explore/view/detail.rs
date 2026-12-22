// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 探索条目详情页：返回链接、页头、事实信息与条目特有内容。
//! 对应 Electron `packages/app/src/explore/{route,plugins,skills}.tsx` 的详情面。

use gpui::prelude::*;
use gpui::{AnyElement, App, Div, Stateful, Window};

use ui::module::{self, Tone};
use ui::theme::Theme;

use crate::explore::catalog::{
    CatalogPlugin, CatalogSkill, ExploreItem, ExploreSection, InstalledSkill, MarketEntry,
    PluginInfo, PluginState, category_label,
};

use super::{ExploreAction, click};

pub(crate) fn render<F>(theme: &Theme, entry: &MarketEntry, on_action: &F) -> Stateful<Div>
where
    F: Fn(ExploreAction, &mut Window, &mut App) + Clone + 'static,
{
    let mut children: Vec<AnyElement> = Vec::new();
    children.push(back(theme, entry.section, on_action));

    let description = (!entry.description.is_empty()).then_some(entry.description.as_str());
    let mut actions = vec![module::tag(theme, entry.source_label.as_str()).into_any_element()];
    if let Some(badge) = entry.badge.as_deref() {
        actions.push(module::tag(theme, badge).into_any_element());
    }
    let head = module::header(theme, entry.name.clone(), None, description, actions);
    children.push(head.into_any_element());

    let mut blocks: Vec<AnyElement> = Vec::new();
    match &entry.item {
        ExploreItem::Plugin(plugin) => {
            plugin_blocks(theme, plugin, entry, &mut blocks);
        }
        ExploreItem::Skill(skill) => {
            skill_blocks(theme, skill, entry, &mut blocks);
        }
        ExploreItem::CatalogPlugin(plugin) => {
            catalog_plugin_blocks(theme, plugin, &mut blocks);
        }
        ExploreItem::CatalogSkill(skill) => {
            catalog_skill_blocks(theme, skill, &mut blocks);
        }
    }
    children.push(module::group_stack(blocks).into_any_element());

    module::page("explore-detail-page", false, children)
}

fn back<F>(theme: &Theme, section: ExploreSection, on_action: &F) -> AnyElement
where
    F: Fn(ExploreAction, &mut Window, &mut App) + Clone + 'static,
{
    let label = match section {
        ExploreSection::Plugins => "返回插件列表",
        ExploreSection::Skills => "返回技能列表",
    };
    module::back(
        theme,
        "explore-back",
        label,
        click(on_action, ExploreAction::Back),
    )
    .into_any_element()
}

fn plugin_blocks(
    theme: &Theme,
    plugin: &PluginInfo,
    entry: &MarketEntry,
    blocks: &mut Vec<AnyElement>,
) {
    if let PluginState::Failed { error, .. } = &plugin.state {
        let message = if error.is_empty() {
            "插件未能正常加载。".to_string()
        } else {
            format!("加载失败：{error}")
        };
        blocks.push(module::status_box(theme, message, Tone::Danger).into_any_element());
    }

    let mut facts =
        vec![module::fact_row(theme, "来源", entry.source_label.as_str()).into_any_element()];
    if let Some(display) = &plugin.display {
        if let Some(author) = non_empty(&display.author) {
            facts.push(module::fact_row(theme, "作者", author).into_any_element());
        }
        if let Some(repository) = non_empty(&display.repository) {
            facts.push(module::fact_row(theme, "仓库", repository).into_any_element());
        }
        if let Some(tools) = display.tools.as_deref() {
            if !tools.is_empty() {
                let values = tools.iter().map(String::as_str).collect();
                blocks.push(list_section(theme, "工具", values).into_any_element());
            }
        }
        if let Some(skills) = display.skills.as_ref() {
            if !skills.is_empty() {
                let values = skills.iter().map(|skill| skill.name.as_str()).collect();
                blocks.push(list_section(theme, "附带技能", values).into_any_element());
            }
        }
    }
    blocks.insert(0, facts_card(theme, facts));
}

fn skill_blocks(
    theme: &Theme,
    skill: &InstalledSkill,
    entry: &MarketEntry,
    blocks: &mut Vec<AnyElement>,
) {
    let facts = vec![
        module::fact_row(theme, "来源", entry.source_label.as_str()).into_any_element(),
        module::fact_row(theme, "路径", skill.path.as_str()).into_any_element(),
        module::fact_row(
            theme,
            "自动调用",
            if skill.autoinvoke { "开启" } else { "关闭" },
        )
        .into_any_element(),
    ];
    blocks.push(facts_card(theme, facts));
    blocks.push(
        module::section(
            theme,
            "SKILL.md",
            module::code_block(theme, skill.content.clone(), false).into_any_element(),
        )
        .into_any_element(),
    );
}

fn catalog_plugin_blocks(theme: &Theme, entry: &CatalogPlugin, blocks: &mut Vec<AnyElement>) {
    let mut facts = vec![
        module::fact_row(theme, "作者", entry.author.as_str()).into_any_element(),
        module::fact_row(theme, "包名", entry.package.as_str()).into_any_element(),
    ];
    if !entry.repository.is_empty() {
        facts.push(module::fact_row(theme, "仓库", entry.repository.as_str()).into_any_element());
    }
    if let Some(version) = entry.version.as_deref() {
        facts.push(module::fact_row(theme, "版本", format!("v{version}")).into_any_element());
    }
    blocks.push(facts_card(theme, facts));

    if let Some(details) = entry.details.as_deref().filter(|text| !text.is_empty()) {
        blocks.push(
            module::section(
                theme,
                "详情",
                module::code_block(theme, details.to_owned(), false).into_any_element(),
            )
            .into_any_element(),
        );
    }
    if !entry.tools.is_empty() {
        let values = entry.tools.iter().map(String::as_str).collect();
        blocks.push(list_section(theme, "工具", values).into_any_element());
    }
    if !entry.mcp_servers.is_empty() {
        let values = entry.mcp_servers.iter().map(String::as_str).collect();
        blocks.push(list_section(theme, "MCP 服务器", values).into_any_element());
    }
    if !entry.skills.is_empty() {
        let values = entry
            .skills
            .iter()
            .map(|skill| skill.name.as_str())
            .collect();
        blocks.push(list_section(theme, "附带技能", values).into_any_element());
    }
}

fn catalog_skill_blocks(theme: &Theme, entry: &CatalogSkill, blocks: &mut Vec<AnyElement>) {
    let category = entry.category.map(category_label).unwrap_or("其他");
    let facts = vec![module::fact_row(theme, "分类", category).into_any_element()];
    blocks.push(facts_card(theme, facts));

    let instructions = if entry.instructions.trim().is_empty() {
        format!("# {}\n\n{}", entry.title, entry.description)
    } else {
        entry.instructions.clone()
    };
    blocks.push(
        module::section(
            theme,
            "指令预览",
            module::code_block(theme, instructions, false).into_any_element(),
        )
        .into_any_element(),
    );
}

fn facts_card(theme: &Theme, facts: Vec<AnyElement>) -> AnyElement {
    module::note_card(theme)
        .child(module::fact_stack(facts))
        .into_any_element()
}

fn list_section(theme: &Theme, title: &str, values: Vec<&str>) -> AnyElement {
    let rows: Vec<AnyElement> = values
        .into_iter()
        .map(|value| {
            module::inset_row(theme)
                .child(module::meta_text(theme, value))
                .into_any_element()
        })
        .collect();
    module::section(theme, title, module::card_stack(rows).into_any_element()).into_any_element()
}

fn non_empty(value: &Option<String>) -> Option<&str> {
    value.as_deref().filter(|text| !text.is_empty())
}
