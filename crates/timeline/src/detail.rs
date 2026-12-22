// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 时间线展示细节配置与通知分类。
//!
//! 对应 `packages/session-ui/src/timeline/detail.ts`；用于第二套行投影决定
//! 内容是否可见以及按何种方式分组。

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::message::{
    AssistantContent, CompactionMessage, CompactionReason, CompactionStatus, SessionMessageInfo,
};
use crate::tool::shell_result_failed;

/// 某类内容的展示位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TimelinePlacement {
    Separate,
    Grouped,
    Hidden,
}

/// 某类内容的默认展开状态。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TimelineExpansion {
    Collapsed,
    Expanded,
}

/// 单个展示分类的配置；通知、子代理等分类没有 `details` 字段。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimelineCategoryDetail {
    pub placement: TimelinePlacement,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub details: Option<TimelineExpansion>,
}

/// 时间线细节配置。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimelineDetail {
    pub shell: TimelineCategoryDetail,
    pub edit: TimelineCategoryDetail,
    pub thinking: TimelineCategoryDetail,
    pub subagents: TimelineCategoryDetail,
    pub notices: TimelineCategoryDetail,
    pub tools: TimelineCategoryDetail,
    pub commentary: TimelineCategoryDetail,
}

/// 预设方案。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TimelinePreset {
    pub id: &'static str,
    pub value: TimelineDetail,
}

fn detailed(placement: TimelinePlacement, details: TimelineExpansion) -> TimelineCategoryDetail {
    TimelineCategoryDetail {
        placement,
        details: Some(details),
    }
}

fn simple(placement: TimelinePlacement) -> TimelineCategoryDetail {
    TimelineCategoryDetail {
        placement,
        details: None,
    }
}

/// 内置的时间线展示预设。
pub fn timeline_presets() -> Vec<TimelinePreset> {
    use TimelineExpansion::{Collapsed, Expanded};
    use TimelinePlacement::{Grouped, Hidden, Separate};
    vec![
        TimelinePreset {
            id: "everything",
            value: TimelineDetail {
                shell: detailed(Separate, Expanded),
                edit: detailed(Separate, Expanded),
                thinking: detailed(Separate, Expanded),
                subagents: simple(Separate),
                notices: simple(Separate),
                tools: simple(Separate),
                commentary: simple(Separate),
            },
        },
        TimelinePreset {
            id: "detailed",
            value: TimelineDetail {
                shell: detailed(Separate, Expanded),
                edit: detailed(Separate, Expanded),
                thinking: detailed(Grouped, Collapsed),
                subagents: simple(Separate),
                notices: simple(Grouped),
                tools: simple(Grouped),
                commentary: simple(Separate),
            },
        },
        TimelinePreset {
            id: "compact",
            value: TimelineDetail {
                shell: detailed(Grouped, Collapsed),
                edit: detailed(Grouped, Collapsed),
                thinking: detailed(Grouped, Collapsed),
                subagents: simple(Separate),
                notices: simple(Grouped),
                tools: simple(Grouped),
                commentary: simple(Separate),
            },
        },
        TimelinePreset {
            id: "quiet",
            value: TimelineDetail {
                shell: detailed(Hidden, Collapsed),
                edit: detailed(Grouped, Collapsed),
                thinking: detailed(Hidden, Collapsed),
                subagents: simple(Separate),
                notices: simple(Hidden),
                tools: simple(Hidden),
                commentary: simple(Separate),
            },
        },
        TimelinePreset {
            id: "text-only",
            value: TimelineDetail {
                shell: detailed(Hidden, Collapsed),
                edit: detailed(Hidden, Collapsed),
                thinking: detailed(Hidden, Collapsed),
                subagents: simple(Hidden),
                notices: simple(Hidden),
                tools: simple(Hidden),
                commentary: simple(Separate),
            },
        },
    ]
}

/// 查找与给定配置等价的预设 ID。
pub fn timeline_preset(value: &TimelineDetail) -> Option<&'static str> {
    timeline_presets()
        .into_iter()
        .find(|preset| {
            let current = [
                (value.shell, preset.value.shell),
                (value.edit, preset.value.edit),
                (value.thinking, preset.value.thinking),
                (value.subagents, preset.value.subagents),
                (value.notices, preset.value.notices),
                (value.tools, preset.value.tools),
                (value.commentary, preset.value.commentary),
            ];
            current.into_iter().all(|(current, expected)| {
                current.placement == expected.placement
                    && (current.placement == TimelinePlacement::Hidden
                        || current.details.is_none()
                        || current.details == expected.details)
            })
        })
        .map(|preset| preset.id)
}

/// 内容片段所属的展示分类；文本没有分类。
pub fn timeline_category(content: &AssistantContent) -> Option<&'static str> {
    match content {
        AssistantContent::Text { .. } => None,
        AssistantContent::Reasoning { .. } => Some("thinking"),
        AssistantContent::Tool(tool) => {
            let name = tool.name.as_str();
            if ["shell", "execute", "bash"].contains(&name) {
                Some("shell")
            } else if ["edit", "write", "patch", "apply_patch"].contains(&name) {
                Some("edit")
            } else if ["subagent", "task"].contains(&name) {
                Some("subagents")
            } else {
                Some("tools")
            }
        }
    }
}

/// 按分类名读取展示位置。
pub fn detail_placement(detail: &TimelineDetail, category: &str) -> TimelinePlacement {
    match category {
        "shell" => detail.shell.placement,
        "edit" => detail.edit.placement,
        "thinking" => detail.thinking.placement,
        "subagents" => detail.subagents.placement,
        "notices" => detail.notices.placement,
        "tools" => detail.tools.placement,
        "commentary" => detail.commentary.placement,
        _ => TimelinePlacement::Separate,
    }
}

/// 后台任务报告位置跟随其启动位置，且总是单独成行。
pub fn timeline_notice_placement(
    message: &SessionMessageInfo,
    detail: &TimelineDetail,
) -> TimelinePlacement {
    let source = if matches!(message, SessionMessageInfo::Synthetic(_)) {
        message
            .metadata()
            .and_then(|metadata| metadata.get("source"))
            .and_then(Value::as_str)
    } else {
        None
    };
    let placement = if source == Some("subagent") {
        detail.subagents.placement
    } else {
        detail.notices.placement
    };
    if placement == TimelinePlacement::Hidden {
        return if timeline_notice_required(message) {
            TimelinePlacement::Separate
        } else {
            TimelinePlacement::Hidden
        };
    }
    if source == Some("subagent") || source == Some("shell") {
        TimelinePlacement::Separate
    } else {
        placement
    }
}

/// 通知是否必须展示，即使预设要求隐藏。
pub fn timeline_notice_required(message: &SessionMessageInfo) -> bool {
    if let SessionMessageInfo::Compaction(compaction) = message {
        return compaction_required(compaction);
    }
    let SessionMessageInfo::Synthetic(synthetic) = message else {
        return false;
    };
    let Some(metadata) = synthetic.base.metadata.as_ref() else {
        return false;
    };
    if metadata.get("state").and_then(Value::as_str) == Some("error") {
        return true;
    }
    metadata.get("source").and_then(Value::as_str) == Some("shell")
        && metadata.get("state").and_then(Value::as_str) == Some("completed")
        && shell_result_failed(Some(metadata))
}

fn compaction_required(compaction: &CompactionMessage) -> bool {
    compaction.status != CompactionStatus::Completed
        || compaction.reason == CompactionReason::Manual
}
