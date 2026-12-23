// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! `question` 工具：把模型的问题转换成表单并等待用户答复。

use protocol::form::{
    FormAnswer, FormField, FormOption, FormValue, MultiselectField, StringField,
};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::error::KernelError;
use crate::tool::{ToolDefinition, parse_args};

pub(crate) const NAME: &str = "question";

const DESCRIPTION: &str = "Use this tool when you need to ask the user questions during execution. This allows you to:
1. Gather user preferences or requirements
2. Clarify ambiguous instructions
3. Get decisions on implementation choices as you work
4. Offer choices to the user about what direction to take.

Usage notes:
- A \"Type your own answer\" option is added automatically; don't include a separate option for free form answers
- Set `multiple: true` to allow selecting more than one option
- If you recommend a specific option, make that the first option in the list and add \"(Recommended)\" at the end of the label";

/// 单个问题；对应 TS `Question.Prompt`。
#[derive(Clone, Debug, Deserialize)]
pub(crate) struct QuestionPrompt {
    pub(crate) question: String,
    pub(crate) header: String,
    pub(crate) options: Vec<QuestionOption>,
    #[serde(default)]
    pub(crate) multiple: Option<bool>,
}

/// 问题选项。
#[derive(Clone, Debug, Deserialize)]
pub(crate) struct QuestionOption {
    pub(crate) label: String,
    pub(crate) description: String,
}

#[derive(Deserialize)]
struct QuestionInput {
    questions: Vec<QuestionPrompt>,
}

pub(crate) fn definition() -> ToolDefinition {
    ToolDefinition {
        name: NAME.to_owned(),
        description: DESCRIPTION.to_owned(),
        parameters: json!({
            "type": "object",
            "properties": {
                "questions": {
                    "type": "array",
                    "minItems": 1,
                    "description": "Questions to ask",
                    "items": {
                        "type": "object",
                        "properties": {
                            "question": {
                                "type": "string",
                                "description": "Complete question"
                            },
                            "header": {
                                "type": "string",
                                "description": "Very short label (max 30 chars)"
                            },
                            "options": {
                                "type": "array",
                                "description": "Available choices",
                                "items": {
                                    "type": "object",
                                    "properties": {
                                        "label": {
                                            "type": "string",
                                            "description": "Display text (1-5 words, concise)"
                                        },
                                        "description": {
                                            "type": "string",
                                            "description": "Explanation of choice"
                                        }
                                    },
                                    "required": ["label", "description"]
                                }
                            },
                            "multiple": {
                                "type": "boolean",
                                "description": "Allow selecting multiple choices"
                            }
                        },
                        "required": ["question", "header", "options"]
                    }
                }
            },
            "required": ["questions"]
        }),
    }
}

/// 解析模型参数；问题列表为空时拒绝。
pub(crate) fn parse(arguments: Value) -> Result<Vec<QuestionPrompt>, KernelError> {
    let input: QuestionInput = parse_args(NAME, arguments)?;
    if input.questions.is_empty() {
        return Err(KernelError::InvalidRequest(
            "invalid arguments for tool `question`: questions must be non-empty".to_owned(),
        ));
    }
    Ok(input.questions)
}

/// 把问题转换成表单字段：`q0..qN`，选项 value/label 都取 label，并允许自定义答案。
pub(crate) fn fields(questions: &[QuestionPrompt]) -> Vec<FormField> {
    questions
        .iter()
        .enumerate()
        .map(|(index, question)| {
            let key = format!("q{index}");
            let options: Vec<FormOption> = question
                .options
                .iter()
                .map(|option| FormOption {
                    value: option.label.clone(),
                    label: option.label.clone(),
                    description: Some(option.description.clone()),
                })
                .collect();
            if question.multiple == Some(true) {
                FormField::Multiselect(MultiselectField {
                    key,
                    title: Some(question.header.clone()),
                    description: Some(question.question.clone()),
                    required: None,
                    hidden: None,
                    when: None,
                    options,
                    min_items: None,
                    max_items: None,
                    custom: Some(true),
                    default: None,
                })
            } else {
                FormField::String(StringField {
                    key,
                    title: Some(question.header.clone()),
                    description: Some(question.question.clone()),
                    required: None,
                    hidden: None,
                    when: None,
                    format: None,
                    min_length: None,
                    max_length: None,
                    pattern: None,
                    placeholder: None,
                    default: None,
                    options: Some(options),
                    custom: Some(true),
                })
            }
        })
        .collect()
}

/// 按问题顺序提取答复；未答复的问题输出空数组，标量包装成单元素数组。
pub(crate) fn answers(count: usize, answer: &FormAnswer) -> Vec<Vec<String>> {
    (0..count)
        .map(|index| match answer.get(&format!("q{index}")) {
            None => Vec::new(),
            Some(FormValue::Array(items)) => items.clone(),
            Some(FormValue::String(value)) => vec![value.clone()],
            Some(FormValue::Number(value)) => vec![value.to_string()],
            Some(FormValue::Bool(value)) => vec![value.to_string()],
        })
        .collect()
}

/// 生成给模型阅读的答复摘要。
pub(crate) fn model_content(questions: &[QuestionPrompt], answers: &[Vec<String>]) -> String {
    let formatted = questions
        .iter()
        .enumerate()
        .map(|(index, question)| {
            let answer = answers
                .get(index)
                .filter(|answer| !answer.is_empty())
                .map(|answer| answer.join(", "))
                .unwrap_or_else(|| "Unanswered".to_owned());
            format!("\"{}\"=\"{answer}\"", question.question)
        })
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "User has answered your questions: {formatted}. You can now continue with the user's answers in mind."
    )
}
