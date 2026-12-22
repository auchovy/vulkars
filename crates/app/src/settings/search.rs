// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 设置搜索索引与排序：仅覆盖通用与提供商两个分页。

use crate::navigation::SettingsPage;

/// 索引中的一条设置项。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsSearchItem {
    pub id: String,
    pub title: String,
    pub description: String,
    pub keywords: String,
    pub owner: String,
    pub page_name: String,
    pub page: SettingsPage,
    pub top_level: bool,
}

/// 搜索结果的展示分类。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsSearchCategory {
    Pages,
    Settings,
}

impl SettingsSearchCategory {
    pub fn label(self) -> &'static str {
        match self {
            Self::Pages => "页面",
            Self::Settings => "设置",
        }
    }
}

impl SettingsSearchItem {
    pub fn category(&self) -> SettingsSearchCategory {
        if self.top_level {
            SettingsSearchCategory::Pages
        } else {
            SettingsSearchCategory::Settings
        }
    }
}

/// 构建搜索索引：两个分页入口与少量常用设置项。
pub fn settings_search_index() -> Vec<SettingsSearchItem> {
    let pages = [
        (
            "page|general",
            "通用",
            "general 设置 外观 界面 字体 代码字体 界面字号 正文字号 工作步骤",
            "管理外观、字体、界面字号、正文字号与工作步骤展示等常规偏好。",
            SettingsPage::General,
        ),
        (
            "page|providers",
            "提供商",
            "provider api key 自定义 端点 供应商",
            "管理模型服务、API 密钥与自定义端点。",
            SettingsPage::Providers,
        ),
    ];
    let entries = [
        (
            "general|appearance",
            "外观",
            "theme color scheme 主题 浅色 深色 跟随系统",
            "选择浅色、深色，或跟随系统外观。",
            SettingsPage::General,
        ),
        (
            "general|font",
            "界面字体",
            "font 字体 字体族",
            "选择整个界面使用的字体。",
            SettingsPage::General,
        ),
        (
            "general|code-font",
            "代码字体",
            "code font 等宽字体 monospace 代码",
            "选择代码块与行内代码使用的等宽字体。",
            SettingsPage::General,
        ),
        (
            "general|ui-font-size",
            "界面字号",
            "ui font size 字号 界面 文字大小",
            "调整界面文字的大小。",
            SettingsPage::General,
        ),
        (
            "general|font-size",
            "正文字号",
            "font size 字号 正文 文字大小",
            "调整对话正文的文字大小。",
            SettingsPage::General,
        ),
        (
            "general|transcript-view",
            "工作步骤展示",
            "工作详情 步骤 展示 transcript 精简 标准 详细 完整",
            "选择每轮工作展开前显示的步骤内容量。",
            SettingsPage::General,
        ),
        (
            "providers|custom",
            "添加自定义提供商",
            "custom provider 自定义 端点 base url",
            "通过基础 URL 和模型连接任何兼容 OpenAI 的服务端点。",
            SettingsPage::Providers,
        ),
        (
            "providers|accounts",
            "账户与 API 密钥",
            "account credential key 账号 凭据",
            "管理已保存的 API 密钥与账户。",
            SettingsPage::Providers,
        ),
        (
            "providers|popular",
            "热门提供商",
            "popular connect 连接",
            "连接常用的模型提供商。",
            SettingsPage::Providers,
        ),
    ];

    let mut items: Vec<SettingsSearchItem> = pages
        .into_iter()
        .map(
            |(id, title, keywords, description, page)| SettingsSearchItem {
                id: id.to_owned(),
                title: title.to_owned(),
                description: description.to_owned(),
                keywords: keywords.to_owned(),
                owner: String::new(),
                page_name: "页面".to_owned(),
                page,
                top_level: true,
            },
        )
        .collect();
    items.extend(
        entries.into_iter().map(
            |(id, title, keywords, description, page)| SettingsSearchItem {
                id: id.to_owned(),
                title: title.to_owned(),
                description: description.to_owned(),
                keywords: keywords.to_owned(),
                owner: String::new(),
                page_name: super::to_ui_section(page).label().to_owned(),
                page,
                top_level: false,
            },
        ),
    );
    items
}

/// 归一化查询：全角转半角、转小写、合并空白。
pub fn normalize(value: &str) -> String {
    let mut normalized = String::with_capacity(value.len());
    for ch in value.chars() {
        let mapped = match ch as u32 {
            0x3000 => ' ',
            0xff01..=0xff5e => char::from_u32(ch as u32 - 0xfee0).unwrap_or(ch),
            _ => ch,
        };
        for lower in mapped.to_lowercase() {
            normalized.push(lower);
        }
    }
    normalized.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// 子序列模糊匹配得分：查询字符按顺序出现在目标中时返回覆盖率。
fn fuzzy_score(query: &str, target: &str) -> f64 {
    if query.is_empty() || target.is_empty() {
        return 0.;
    }
    if query == target {
        return 1.;
    }
    let chars: Vec<char> = query.chars().collect();
    let mut index = 0;
    for ch in target.chars() {
        if index < chars.len() && chars[index] == ch {
            index += 1;
        }
    }
    if index < chars.len() {
        return 0.;
    }
    (chars.len() as f64) / (target.chars().count() as f64)
}

/// 按查询过滤并排序设置条目；无查询时返回空列表。
pub fn rank(query: &str, items: &[SettingsSearchItem]) -> Vec<SettingsSearchItem> {
    let value = normalize(query);
    if value.is_empty() {
        return Vec::new();
    }

    let mut ranked: Vec<(SettingsSearchItem, u8)> = items
        .iter()
        .filter_map(|item| score_item(&value, item).map(|score| (item.clone(), score)))
        .collect();

    ranked.sort_by(|(a, a_score), (b, b_score)| {
        b.top_level
            .cmp(&a.top_level)
            .then_with(|| b_score.cmp(a_score))
            .then_with(|| a.title.cmp(&b.title))
            .then_with(|| a.id.cmp(&b.id))
    });

    ranked.into_iter().map(|(item, _)| item).collect()
}

fn score_item(query: &str, item: &SettingsSearchItem) -> Option<u8> {
    let tokens: Vec<&str> = query.split(' ').collect();
    let title = normalize(&item.title);
    let keywords = normalize(&item.keywords);
    let primary = normalize(&format!("{} {}", item.title, item.keywords));
    let description = normalize(&item.description);
    let fuzzy = fuzzy_score(query, &title).max(fuzzy_score(query, &keywords));
    let primary_with_description = format!("{primary} {description}");

    if !tokens
        .iter()
        .any(|token| primary_with_description.contains(token))
        && fuzzy < 0.6
    {
        return None;
    }

    let every = |haystack: &str| tokens.iter().all(|token| haystack.contains(token));
    let score = if title == query {
        5
    } else if every(&title) {
        4
    } else if every(&primary) {
        3
    } else if every(&format!("{primary} {description}")) {
        2
    } else if fuzzy >= 0.6 {
        1
    } else {
        0
    };
    (score > 0).then_some(score)
}

/// 取排名最前的条目，并让同一分类连续显示。
pub fn group_results(ranked: &[SettingsSearchItem]) -> Vec<SettingsSearchItem> {
    let top = &ranked[..ranked.len().min(60)];
    let mut categories: Vec<SettingsSearchCategory> = Vec::new();
    for item in top {
        let category = item.category();
        if !categories.contains(&category) {
            categories.push(category);
        }
    }
    categories
        .into_iter()
        .flat_map(|category| {
            top.iter()
                .filter(move |item| item.category() == category)
                .cloned()
        })
        .collect()
}
