// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

use std::collections::BTreeMap;

pub type FormAnswer = BTreeMap<String, FormValue>;

#[derive(Clone, Debug, PartialEq)]
pub enum FormValue {
    Text(String),
    Bool(bool),
    Number(f64),
    Multiple(Vec<String>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormFieldKind {
    String,
    Boolean,
    Number,
    Integer,
    Multiselect,
    External,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FormCondition {
    pub key: String,
    pub op: String,
    pub value: FormValue,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FormField {
    pub key: String,
    pub kind: FormFieldKind,
    pub title: Option<String>,
    pub description: Option<String>,
    pub hidden: bool,
    pub default: Option<FormValue>,
    pub when: Option<Vec<FormCondition>>,
    pub required: bool,
    pub custom: bool,
    pub placeholder: Option<String>,
    pub url: Option<String>,
}

impl FormField {
    pub fn text(key: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            kind: FormFieldKind::String,
            title: None,
            description: None,
            hidden: false,
            default: None,
            when: None,
            required: false,
            custom: false,
            placeholder: None,
            url: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MethodKind {
    Key,
    OAuth,
    Command,
    External,
    Env,
}

#[derive(Clone, Debug, PartialEq)]
pub struct IntegrationMethod {
    pub id: Option<String>,
    pub kind: MethodKind,
    pub label: Option<String>,
    pub command: Vec<String>,
    pub form: Option<Vec<FormField>>,
}

impl IntegrationMethod {
    pub fn key(label: impl Into<String>) -> Self {
        Self {
            id: None,
            kind: MethodKind::Key,
            label: Some(label.into()),
            command: Vec::new(),
            form: None,
        }
    }

    pub fn oauth(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: Some(id.into()),
            kind: MethodKind::OAuth,
            label: Some(label.into()),
            command: Vec::new(),
            form: None,
        }
    }

    pub fn command(id: impl Into<String>, label: impl Into<String>, command: Vec<String>) -> Self {
        Self {
            id: Some(id.into()),
            kind: MethodKind::Command,
            label: Some(label.into()),
            command,
            form: None,
        }
    }

    pub fn external(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: Some(id.into()),
            kind: MethodKind::External,
            label: Some(label.into()),
            command: Vec::new(),
            form: None,
        }
    }

    pub fn env() -> Self {
        Self {
            id: Some("env".to_string()),
            kind: MethodKind::Env,
            label: None,
            command: Vec::new(),
            form: None,
        }
    }

    pub fn label_text(&self) -> &str {
        self.label.as_deref().unwrap_or("API 密钥")
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct IntegrationInfo {
    pub id: String,
    pub name: String,
    pub methods: Vec<IntegrationMethod>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ProviderCatalog {
    pub integration: Option<IntegrationInfo>,
    pub methods: Vec<IntegrationMethod>,
}

/// 过滤 `env` 方法并将 API key 排到最后，与 TUI 的顺序一致。
pub fn connect_methods(integration: &IntegrationInfo) -> Vec<IntegrationMethod> {
    let mut methods = integration
        .methods
        .iter()
        .filter(|method| method.kind != MethodKind::Env)
        .cloned()
        .collect::<Vec<_>>();

    methods.sort_by_key(|method| method.kind == MethodKind::Key);
    methods
}

/// 隐藏字段的默认值，以及满足 `when` 条件的默认值，按字段顺序填入。
pub fn provider_form_defaults(fields: Option<&[FormField]>) -> FormAnswer {
    let mut answer = FormAnswer::new();

    for field in fields.unwrap_or(&[]) {
        if field.kind == FormFieldKind::External || !field.hidden {
            continue;
        }

        let Some(default) = field.default.as_ref() else {
            continue;
        };

        let active = field.when.as_ref().map_or(true, |conditions| {
            conditions.iter().all(|condition| {
                let Some(actual) = answer.get(&condition.key) else {
                    return false;
                };
                let equal = match (actual, &condition.value) {
                    (FormValue::Multiple(items), FormValue::Text(value)) => {
                        items.iter().any(|item| item == value)
                    }
                    (left, right) => left == right,
                };

                if condition.op == "eq" {
                    equal
                } else {
                    !equal
                }
            })
        });

        if active {
            answer.insert(field.key.clone(), default.clone());
        }
    }

    answer
}
