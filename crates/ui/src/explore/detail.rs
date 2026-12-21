// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 探索页详情面板：插件与技能条目的字段、列表、说明与状态操作标签。

use gpui::{AnyElement, Div, FontWeight, div, prelude::*, px};

use crate::theme::Theme;

use super::{first_char, tone_color};

/// 选中的详情条目；展示字段全部借用自调用方投影。
pub struct DetailView<'a> {
    pub name: &'a str,
    pub tone: usize,
    pub source_label: &'a str,
    pub description: &'a str,
    pub failed: bool,
    pub badge: Option<&'a str>,
    /// 条目未安装、可安装时为真；决定操作标签的强调样式。
    pub installable: bool,
    pub content: DetailContentView<'a>,
}

/// 不同条目类型特有的详情字段。
pub enum DetailContentView<'a> {
    Plugin(PluginDetailView<'a>),
    Skill(SkillDetailView<'a>),
    CatalogPlugin(CatalogPluginDetailView<'a>),
    CatalogSkill(CatalogSkillDetailView<'a>),
}

/// 已安装插件的详情字段。
pub struct PluginDetailView<'a> {
    /// `Some` 表示加载失败；空串时由组件回退为默认提示。
    pub failed_error: Option<&'a str>,
    pub author: Option<&'a str>,
    pub repository: Option<&'a str>,
    pub tools: Vec<&'a str>,
    pub skills: Vec<&'a str>,
}

/// 已安装技能的详情字段。
pub struct SkillDetailView<'a> {
    pub path: &'a str,
    pub autoinvoke: bool,
    pub content: &'a str,
}

/// 可安装目录插件的详情字段。
pub struct CatalogPluginDetailView<'a> {
    pub author: &'a str,
    pub package: &'a str,
    pub details: Option<&'a str>,
    pub tools: Vec<&'a str>,
    pub mcp_servers: Vec<&'a str>,
    pub skills: Vec<&'a str>,
    pub version: Option<&'a str>,
}

/// 可安装目录技能的详情字段。
pub struct CatalogSkillDetailView<'a> {
    /// 已解析的分类标签；`None` 时展示「其他」。
    pub category: Option<&'a str>,
    pub title: &'a str,
    pub description: &'a str,
    pub instructions: &'a str,
}

/// 渲染详情面板；没有选中条目时展示占位提示。
pub fn render(theme: &Theme, view: Option<&DetailView<'_>>) -> AnyElement {
    let Some(view) = view else {
        return div()
            .w(theme.layout.side_panel_width)
            .flex_shrink_0()
            .h_full()
            .border_l(px(1.))
            .border_color(theme.colors.hairline)
            .bg(theme.colors.sidebar_bg)
            .flex()
            .items_center()
            .justify_center()
            .p(px(20.))
            .text_size(px(13.))
            .text_color(theme.colors.text_muted)
            .child("选择一项查看详情")
            .into_any_element();
    };

    let mut children: Vec<AnyElement> = Vec::new();

    children.push(
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(10.))
            .child(
                div()
                    .size(px(36.))
                    .flex_shrink_0()
                    .rounded(theme.layout.menu_item_radius)
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(tone_color(theme, view.tone))
                    .text_color(theme.colors.main_bg)
                    .text_size(px(15.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(first_char(view.name)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .text_size(px(15.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(view.name.to_owned()),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(theme.colors.text_muted)
                            .child(format!("来源：{}", view.source_label)),
                    ),
            )
            .into_any_element(),
    );

    children.push(
        div()
            .text_size(px(13.))
            .text_color(theme.colors.text_row)
            .child(if view.description.is_empty() {
                "暂无描述".to_string()
            } else {
                view.description.to_owned()
            })
            .into_any_element(),
    );

    match &view.content {
        DetailContentView::Plugin(plugin) => {
            if let Some(error) = plugin.failed_error {
                let message = if error.is_empty() {
                    "插件未能正常加载。"
                } else {
                    error
                };
                children.push(detail_note(theme, "加载失败", message).into_any_element());
            }

            if let Some(author) = plugin.author {
                children.push(detail_kv(theme, "作者", author).into_any_element());
            }

            if let Some(repository) = plugin.repository {
                children.push(detail_kv(theme, "仓库", repository).into_any_element());
            }

            if !plugin.tools.is_empty() {
                children.push(detail_list(theme, "工具", &plugin.tools).into_any_element());
            }

            if !plugin.skills.is_empty() {
                children
                    .push(detail_list(theme, "附带技能", &plugin.skills).into_any_element());
            }
        }
        DetailContentView::Skill(skill) => {
            children.push(detail_kv(theme, "路径", skill.path).into_any_element());
            children.push(
                detail_kv(
                    theme,
                    "自动调用",
                    if skill.autoinvoke { "开启" } else { "关闭" },
                )
                .into_any_element(),
            );
            children.push(detail_note(theme, "SKILL.md", skill.content).into_any_element());
        }
        DetailContentView::CatalogPlugin(entry) => {
            children.push(detail_kv(theme, "作者", entry.author).into_any_element());
            children.push(detail_kv(theme, "包名", entry.package).into_any_element());
            if let Some(details) = entry.details {
                children.push(detail_note(theme, "详情", details).into_any_element());
            }
            if !entry.tools.is_empty() {
                children.push(detail_list(theme, "工具", &entry.tools).into_any_element());
            }
            if !entry.mcp_servers.is_empty() {
                children.push(
                    detail_list(theme, "MCP 服务器", &entry.mcp_servers).into_any_element(),
                );
            }
            if !entry.skills.is_empty() {
                children.push(detail_list(theme, "附带技能", &entry.skills).into_any_element());
            }
            if let Some(version) = entry.version {
                children.push(detail_kv(theme, "版本", version).into_any_element());
            }
        }
        DetailContentView::CatalogSkill(entry) => {
            children.push(
                detail_kv(theme, "分类", entry.category.unwrap_or("其他")).into_any_element(),
            );
            let instructions = if entry.instructions.trim().is_empty() {
                format!("# {}\n\n{}", entry.title, entry.description)
            } else {
                entry.instructions.to_owned()
            };
            children.push(
                detail_note(theme, "指令预览", &instructions).into_any_element(),
            );
        }
    }

    children.push(
        div()
            .mt(px(4.))
            .h(px(30.))
            .px(px(12.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(theme.layout.menu_item_radius)
            .bg(if view.installable {
                theme.colors.accent
            } else {
                theme.colors.active_bg
            })
            .text_color(if view.installable {
                theme.colors.main_bg
            } else {
                theme.colors.text_secondary
            })
            .text_size(px(12.))
            .font_weight(FontWeight::MEDIUM)
            .child(if view.failed {
                "查看原因"
            } else if view.badge == Some("有更新") {
                "更新"
            } else if view.installable {
                "安装"
            } else {
                "已安装"
            })
            .into_any_element(),
    );

    div()
        .id("explore-detail")
        .w(theme.layout.side_panel_width)
        .flex_shrink_0()
        .h_full()
        .min_h(px(0.))
        .border_l(px(1.))
        .border_color(theme.colors.hairline)
        .bg(theme.colors.sidebar_bg)
        .flex()
        .flex_col()
        .gap(px(12.))
        .overflow_y_scroll()
        .p(px(20.))
        .children(children)
        .into_any_element()
}

fn detail_kv(theme: &Theme, label: &str, value: &str) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(4.))
        .child(
            div()
                .text_size(px(11.))
                .text_color(theme.colors.text_muted)
                .child(label.to_owned()),
        )
        .child(
            div()
                .text_size(px(12.))
                .text_color(theme.colors.text_row)
                .child(value.to_owned()),
        )
}

fn detail_list(theme: &Theme, label: &str, values: &[&str]) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(4.))
        .child(
            div()
                .text_size(px(11.))
                .text_color(theme.colors.text_muted)
                .child(label.to_owned()),
        )
        .children(values.iter().map(|value| {
            div()
                .text_size(px(12.))
                .text_color(theme.colors.text_row)
                .child((*value).to_owned())
        }))
}

fn detail_note(theme: &Theme, label: &str, value: &str) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .p(px(10.))
        .rounded(theme.layout.menu_item_radius)
        .border(px(1.))
        .border_color(theme.colors.hairline)
        .bg(theme.colors.raised_bg)
        .child(
            div()
                .text_size(px(11.))
                .text_color(theme.colors.text_muted)
                .child(label.to_owned()),
        )
        .child(
            div()
                .text_size(px(12.))
                .text_color(theme.colors.text_row)
                .child(value.to_owned()),
        )
}
