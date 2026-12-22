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
pub struct FormOption {
    pub value: String,
    pub label: String,
    pub description: Option<String>,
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
    pub options: Vec<FormOption>,
    pub min_items: Option<u32>,
    pub max_items: Option<u32>,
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
            options: Vec::new(),
            min_items: None,
            max_items: None,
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

/// 判断字段在当前答案下是否可见。
pub fn field_active(field: &FormField, answer: &FormAnswer) -> bool {
    if field.kind == FormFieldKind::External {
        return true;
    }

    let Some(conditions) = field.when.as_ref() else {
        return true;
    };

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

        if condition.op == "eq" { equal } else { !equal }
    })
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

        if field_active(field, &answer) {
            answer.insert(field.key.clone(), default.clone());
        }
    }

    answer
}

/// 把界面表单答案转成 wire 格式。
pub fn protocol_form_answer(answer: &FormAnswer) -> protocol::integration::FormAnswer {
    answer
        .iter()
        .map(|(key, value)| {
            (
                key.clone(),
                protocol::integration::FormValue::from(value.clone()),
            )
        })
        .collect()
}

impl From<FormValue> for protocol::integration::FormValue {
    fn from(value: FormValue) -> Self {
        match value {
            FormValue::Text(value) => Self::String(value),
            FormValue::Bool(value) => Self::Bool(value),
            FormValue::Number(value) => Self::Number(value),
            FormValue::Multiple(value) => Self::Strings(value),
        }
    }
}

impl From<protocol::integration::FormValue> for FormValue {
    fn from(value: protocol::integration::FormValue) -> Self {
        match value {
            protocol::integration::FormValue::String(value) => Self::Text(value),
            protocol::integration::FormValue::Number(value) => Self::Number(value),
            protocol::integration::FormValue::Bool(value) => Self::Bool(value),
            protocol::integration::FormValue::Strings(value) => Self::Multiple(value),
        }
    }
}

fn convert_when_value(value: protocol::integration::FormWhenValue) -> FormValue {
    match value {
        protocol::integration::FormWhenValue::String(value) => FormValue::Text(value),
        protocol::integration::FormWhenValue::Number(value) => FormValue::Number(value),
        protocol::integration::FormWhenValue::Bool(value) => FormValue::Bool(value),
    }
}

fn convert_when(when: Vec<protocol::integration::FormWhen>) -> Vec<FormCondition> {
    when.into_iter()
        .map(|condition| FormCondition {
            key: condition.key,
            op: match condition.op {
                protocol::integration::FormWhenOp::Eq => "eq".to_owned(),
                protocol::integration::FormWhenOp::Neq => "neq".to_owned(),
            },
            value: convert_when_value(condition.value),
        })
        .collect()
}

impl From<protocol::integration::FormOption> for FormOption {
    fn from(option: protocol::integration::FormOption) -> Self {
        Self {
            value: option.value,
            label: option.label,
            description: option.description,
        }
    }
}

impl From<protocol::integration::FormField> for FormField {
    fn from(field: protocol::integration::FormField) -> Self {
        match field {
            protocol::integration::FormField::String {
                key,
                title,
                description,
                required,
                hidden,
                when,
                placeholder,
                default,
                options,
                custom,
                ..
            } => FormField {
                key,
                kind: FormFieldKind::String,
                title,
                description,
                hidden: hidden.unwrap_or(false),
                default: default.map(FormValue::Text),
                when: when.map(convert_when),
                required: required.unwrap_or(false),
                custom: custom.unwrap_or(false),
                placeholder,
                url: None,
                options: options
                    .unwrap_or_default()
                    .into_iter()
                    .map(FormOption::from)
                    .collect(),
                min_items: None,
                max_items: None,
            },
            protocol::integration::FormField::Number {
                key,
                title,
                description,
                required,
                hidden,
                when,
                default,
                ..
            } => FormField {
                key,
                kind: FormFieldKind::Number,
                title,
                description,
                hidden: hidden.unwrap_or(false),
                default: default.map(FormValue::Number),
                when: when.map(convert_when),
                required: required.unwrap_or(false),
                custom: false,
                placeholder: None,
                url: None,
                options: Vec::new(),
                min_items: None,
                max_items: None,
            },
            protocol::integration::FormField::Integer {
                key,
                title,
                description,
                required,
                hidden,
                when,
                default,
                ..
            } => FormField {
                key,
                kind: FormFieldKind::Integer,
                title,
                description,
                hidden: hidden.unwrap_or(false),
                default: default.map(FormValue::Number),
                when: when.map(convert_when),
                required: required.unwrap_or(false),
                custom: false,
                placeholder: None,
                url: None,
                options: Vec::new(),
                min_items: None,
                max_items: None,
            },
            protocol::integration::FormField::Boolean {
                key,
                title,
                description,
                required,
                hidden,
                when,
                default,
            } => FormField {
                key,
                kind: FormFieldKind::Boolean,
                title,
                description,
                hidden: hidden.unwrap_or(false),
                default: default.map(FormValue::Bool),
                when: when.map(convert_when),
                required: required.unwrap_or(false),
                custom: false,
                placeholder: None,
                url: None,
                options: Vec::new(),
                min_items: None,
                max_items: None,
            },
            protocol::integration::FormField::Multiselect {
                key,
                title,
                description,
                required,
                hidden,
                when,
                options,
                min_items,
                max_items,
                custom,
                default,
            } => FormField {
                key,
                kind: FormFieldKind::Multiselect,
                title,
                description,
                hidden: hidden.unwrap_or(false),
                default: default.map(FormValue::Multiple),
                when: when.map(convert_when),
                required: required.unwrap_or(false),
                custom: custom.unwrap_or(false),
                placeholder: None,
                url: None,
                options: options.into_iter().map(FormOption::from).collect(),
                min_items,
                max_items,
            },
            protocol::integration::FormField::External {
                key,
                url,
                title,
                description,
            } => FormField {
                key,
                kind: FormFieldKind::External,
                title,
                description,
                hidden: false,
                default: None,
                when: None,
                required: false,
                custom: false,
                placeholder: None,
                url: Some(url),
                options: Vec::new(),
                min_items: None,
                max_items: None,
            },
        }
    }
}

impl From<protocol::integration::IntegrationMethod> for IntegrationMethod {
    fn from(method: protocol::integration::IntegrationMethod) -> Self {
        match method {
            protocol::integration::IntegrationMethod::OAuth { id, label, form } => Self {
                id: Some(id),
                kind: MethodKind::OAuth,
                label: Some(label),
                command: Vec::new(),
                form: form.map(convert_fields),
            },
            protocol::integration::IntegrationMethod::Command { id, label, command } => Self {
                id: Some(id),
                kind: MethodKind::Command,
                label: Some(label),
                command,
                form: None,
            },
            protocol::integration::IntegrationMethod::Key { label, form } => Self {
                id: None,
                kind: MethodKind::Key,
                label,
                command: Vec::new(),
                form: form.map(convert_fields),
            },
            protocol::integration::IntegrationMethod::External { id, label, form } => Self {
                id: Some(id),
                kind: MethodKind::External,
                label: Some(label),
                command: Vec::new(),
                form: form.map(convert_fields),
            },
            protocol::integration::IntegrationMethod::Env { .. } => Self::env(),
        }
    }
}

fn convert_fields(fields: Vec<protocol::integration::FormField>) -> Vec<FormField> {
    fields.into_iter().map(FormField::from).collect()
}

impl From<protocol::integration::IntegrationInfo> for IntegrationInfo {
    fn from(integration: protocol::integration::IntegrationInfo) -> Self {
        Self {
            id: integration.id,
            name: integration.name,
            methods: integration
                .methods
                .into_iter()
                .map(IntegrationMethod::from)
                .collect(),
        }
    }
}
