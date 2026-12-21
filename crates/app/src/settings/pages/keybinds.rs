// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 键盘快捷键设置分页（对应 `packages/app/src/settings/keybinds/keybinds.tsx`）。

use gpui::{AnyElement, Context, IntoElement, prelude::*};

use ui::theme::Theme;

use crate::settings::Screen;

use super::{
    action_button, chip, controls_row, empty_state, note, page_body, page_header, search_row,
    section,
};

struct CommandEntry {
    id: &'static str,
    title: &'static str,
    group: &'static str,
    default_keybind: Option<&'static str>,
}

const GROUP_ORDER: [&str; 6] = ["通用", "会话", "导航", "模型与智能体", "终端", "提示"];

const COMMANDS: &[CommandEntry] = &[
    CommandEntry {
        id: "command.palette",
        title: "打开命令面板",
        group: "通用",
        default_keybind: Some("mod+shift+p"),
    },
    CommandEntry {
        id: "settings.open",
        title: "打开设置",
        group: "通用",
        default_keybind: Some("mod+comma"),
    },
    CommandEntry {
        id: "sidebar.toggle",
        title: "切换侧边栏",
        group: "通用",
        default_keybind: Some("mod+b"),
    },
    CommandEntry {
        id: "session.new",
        title: "新建会话",
        group: "会话",
        default_keybind: Some("mod+n"),
    },
    CommandEntry {
        id: "session.interrupt",
        title: "中断智能体",
        group: "会话",
        default_keybind: Some("mod+period"),
    },
    CommandEntry {
        id: "session.search",
        title: "搜索会话",
        group: "会话",
        default_keybind: Some("mod+shift+f"),
    },
    CommandEntry {
        id: "nav.back",
        title: "后退",
        group: "导航",
        default_keybind: Some("alt+left"),
    },
    CommandEntry {
        id: "nav.forward",
        title: "前进",
        group: "导航",
        default_keybind: Some("alt+right"),
    },
    CommandEntry {
        id: "nav.home",
        title: "返回首页",
        group: "导航",
        default_keybind: Some("mod+shift+h"),
    },
    CommandEntry {
        id: "model.picker",
        title: "切换模型",
        group: "模型与智能体",
        default_keybind: Some("mod+shift+m"),
    },
    CommandEntry {
        id: "agent.picker",
        title: "切换智能体",
        group: "模型与智能体",
        default_keybind: Some("mod+shift+a"),
    },
    CommandEntry {
        id: "session.btw",
        title: "追问旁支问题",
        group: "模型与智能体",
        default_keybind: None,
    },
    CommandEntry {
        id: "terminal.toggle",
        title: "切换终端",
        group: "终端",
        default_keybind: Some("ctrl+grave"),
    },
    CommandEntry {
        id: "terminal.new",
        title: "新建终端",
        group: "终端",
        default_keybind: Some("ctrl+shift+grave"),
    },
    CommandEntry {
        id: "terminal.clear",
        title: "清空终端",
        group: "终端",
        default_keybind: None,
    },
    CommandEntry {
        id: "composer.focus",
        title: "聚焦输入框",
        group: "提示",
        default_keybind: Some("mod+shift+i"),
    },
    CommandEntry {
        id: "composer.submit",
        title: "发送消息",
        group: "提示",
        default_keybind: Some("enter"),
    },
    CommandEntry {
        id: "composer.newline",
        title: "换行",
        group: "提示",
        default_keybind: Some("shift+enter"),
    },
];

pub(crate) fn render(screen: &Screen, theme: &Theme, cx: &mut Context<Screen>) -> AnyElement {
    let query = screen.keybind_query().trim().to_lowercase();
    let matching: Vec<(usize, &CommandEntry)> = COMMANDS
        .iter()
        .enumerate()
        .filter(|(_, command)| {
            if query.is_empty() {
                return true;
            }
            let binding = effective_keybind(screen, command)
                .map(|value| format_keybind(&value))
                .unwrap_or_else(|| "未设置".to_string());
            let haystack = format!("{} {} {}", command.title, command.group, binding).to_lowercase();
            haystack.contains(&query)
        })
        .collect();

    let controls = search_row(
        screen.keybind_search(theme, cx),
        action_button(
            theme,
            ("settings-keybinds-reset", 0),
            "重置为默认值",
            |screen| {
                screen.edit_settings(|s| s.keybinds.clear());
            },
            cx,
        ),
    );

    let mut children: Vec<AnyElement> = vec![
        page_header(theme, "键盘快捷键", "自定义常用操作的快捷键").into_any_element(),
        controls.into_any_element(),
    ];

    for group in GROUP_ORDER {
        let mut rows: Vec<AnyElement> = Vec::new();
        for (index, command) in &matching {
            if command.group != group {
                continue;
            }
            rows.push(keybind_row(theme, *index, command, screen, cx).into_any_element());
        }
        if !rows.is_empty() {
            children.push(section(theme, Some(group), rows).into_any_element());
        }
    }

    if matching.is_empty() {
        children.push(
            empty_state(
                theme,
                "没有匹配的快捷键",
                "换一个关键词，或重置为默认值。",
            )
            .into_any_element(),
        );
    }

    children.push(
        note(
            theme,
            "点击「取消绑定」会清除该命令的快捷键；重置会清除全部自定义绑定。",
        )
        .into_any_element(),
    );

    page_body(children).into_any_element()
}

fn keybind_row(
    theme: &Theme,
    index: usize,
    command: &CommandEntry,
    screen: &Screen,
    cx: &mut Context<Screen>,
) -> gpui::Div {
    let effective = effective_keybind(screen, command);
    let label = effective
        .as_deref()
        .map(format_keybind)
        .unwrap_or_else(|| "未设置".to_string());
    let mut controls = controls_row().child(chip(theme, label));

    match effective {
        Some(_) => {
            let id = command.id.to_string();
            controls = controls.child(action_button(
                theme,
                ("settings-keybind-unbind", index),
                "取消绑定",
                move |screen| {
                    let id = id.clone();
                    screen.edit_settings(|s| {
                        s.keybinds.insert(id, "none".to_string());
                    });
                },
                cx,
            ));
        }
        None if command.default_keybind.is_some() => {
            let id = command.id.to_string();
            controls = controls.child(action_button(
                theme,
                ("settings-keybind-restore", index),
                "恢复默认",
                move |screen| {
                    let id = id.clone();
                    screen.edit_settings(|s| {
                        s.keybinds.remove(&id);
                    });
                },
                cx,
            ));
        }
        None => {}
    }

    super::row(theme, command.title, "").child(controls)
}

fn effective_keybind(screen: &Screen, command: &CommandEntry) -> Option<String> {
    match screen.settings().keybinds.get(command.id) {
        Some(value) if value == "none" => None,
        Some(value) => Some(value.clone()),
        None => command.default_keybind.map(str::to_string),
    }
}

fn format_keybind(binding: &str) -> String {
    binding
        .split('+')
        .map(|part| match part.to_ascii_lowercase().as_str() {
            "mod" | "ctrl" => "Ctrl".to_string(),
            "shift" => "Shift".to_string(),
            "alt" => "Alt".to_string(),
            "meta" => "Meta".to_string(),
            "comma" => ",".to_string(),
            "period" => ".".to_string(),
            "grave" => "`".to_string(),
            other => {
                let mut chars = other.chars();
                match chars.next() {
                    Some(first) => {
                        first.to_uppercase().collect::<String>() + chars.as_str()
                    }
                    None => String::new(),
                }
            }
        })
        .collect::<Vec<_>>()
        .join("+")
}
