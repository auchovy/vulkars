// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 解析 assistant 正文第一行的 `<step>短标题</step>`。
//!
//! 对应 `packages/core/src/session/runner/step-title.ts`：流式阶段遇到尚未闭合的
//! 标记先隐藏，拿到标题后再一并返回标题与正文；完整文本里没有闭合标记时保持
//! 原样，避免吞掉内容。

const STEP_OPEN: &str = "<step>";
const STEP_CLOSE: &str = "</step>";

/// 解析结果：`title` 为空表示没有标题，`text` 已去掉标签与前导空白。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ParsedStepTitle {
    pub(crate) title: Option<String>,
    pub(crate) text: String,
}

pub(crate) fn parse_step_title(raw: &str, streaming: bool) -> ParsedStepTitle {
    let start = raw.trim_start();
    if start.is_empty() {
        return ParsedStepTitle {
            title: None,
            text: if streaming {
                String::new()
            } else {
                raw.to_owned()
            },
        };
    }

    if let Some(rest) = start.strip_prefix(STEP_OPEN) {
        let Some(close) = rest.find(STEP_CLOSE) else {
            return ParsedStepTitle {
                title: None,
                text: if streaming {
                    String::new()
                } else {
                    raw.to_owned()
                },
            };
        };

        let title = rest[..close]
            .trim()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let text = rest[close + STEP_CLOSE.len()..].trim_start().to_owned();
        return ParsedStepTitle {
            title: (!title.is_empty()).then_some(title),
            text,
        };
    }

    if streaming && STEP_OPEN.starts_with(start) {
        return ParsedStepTitle {
            title: None,
            text: String::new(),
        };
    }

    ParsedStepTitle {
        title: None,
        text: raw.to_owned(),
    }
}
