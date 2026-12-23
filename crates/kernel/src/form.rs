// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 内核表单登记表：创建、查询、答复、取消与字段校验。
//!
//! 表单只保存在内存中，`form.*` 事件经事件总线广播，不写入 durable 日志。
//! 字段校验与 TS `packages/core/src/form.ts` 保持同一套规则。

use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, MutexGuard};

use protocol::event::Event;
use protocol::form::{
    BooleanField, FormAnswer, FormCreateRequest, FormDetail, FormField, FormInfo, FormState,
    FormValue, FormWhen, FormWhenOp, MultiselectField, NumberField, StringField, StringFormat,
};
use protocol::id::{FormId, SessionId};
use regex::Regex;
use tokio::sync::oneshot;

use crate::bus::EventBus;
use crate::error::KernelError;
use crate::ids;

struct Entry {
    info: FormInfo,
    state: FormState,
    waiter: Option<oneshot::Sender<FormState>>,
}

#[derive(Default)]
struct BrokerState {
    forms: HashMap<FormId, Entry>,
    order: Vec<FormId>,
}

/// 挂起与已结算表单的登记表。
pub(crate) struct FormBroker {
    state: Mutex<BrokerState>,
    bus: EventBus,
}

impl FormBroker {
    pub(crate) fn new(bus: EventBus) -> Self {
        Self {
            state: Mutex::default(),
            bus,
        }
    }

    /// 创建表单；调用方未提供 id 时由内核生成。
    pub(crate) fn create(
        &self,
        session_id: SessionId,
        request: FormCreateRequest,
    ) -> Result<FormInfo, KernelError> {
        let (info, _waiter) = self.create_entry(session_id, request, false)?;
        Ok(info)
    }

    /// 创建表单并返回等待结算状态的接收端，供工具阻塞等待用户答复。
    pub(crate) fn ask(
        &self,
        session_id: SessionId,
        request: FormCreateRequest,
    ) -> Result<(FormInfo, oneshot::Receiver<FormState>), KernelError> {
        let (info, waiter) = self.create_entry(session_id, request, true)?;
        let waiter = waiter.expect("ask always creates a waiter");
        Ok((info, waiter))
    }

    fn create_entry(
        &self,
        session_id: SessionId,
        request: FormCreateRequest,
        wait: bool,
    ) -> Result<(FormInfo, Option<oneshot::Receiver<FormState>>), KernelError> {
        validate_fields(&request.fields)?;
        let id = request.id.unwrap_or_else(ids::form_id);
        let info = FormInfo {
            id: id.clone(),
            session_id,
            title: request.title,
            metadata: request.metadata,
            fields: request.fields,
        };
        let mut state = self.lock();
        if state.forms.contains_key(&id) {
            return Err(KernelError::FormAlreadyExists(id));
        }
        let (waiter, receiver) = if wait {
            let (sender, receiver) = oneshot::channel();
            (Some(sender), Some(receiver))
        } else {
            (None, None)
        };
        state.forms.insert(
            id.clone(),
            Entry {
                info: info.clone(),
                state: FormState::Pending,
                waiter,
            },
        );
        state.order.push(id);
        self.bus.publish(Event::FormCreated {
            form: info.clone(),
        });
        Ok((info, receiver))
    }

    /// 列出处于等待状态的表单；传入会话 id 时只返回该会话的表单。
    pub(crate) fn list(&self, session_id: Option<&SessionId>) -> Vec<FormInfo> {
        let state = self.lock();
        state
            .order
            .iter()
            .filter_map(|id| state.forms.get(id))
            .filter(|entry| matches!(entry.state, FormState::Pending))
            .filter(|entry| {
                session_id.is_none_or(|session_id| &entry.info.session_id == session_id)
            })
            .map(|entry| entry.info.clone())
            .collect()
    }

    /// 读取属于指定会话的表单及当前状态。
    pub(crate) fn detail(
        &self,
        session_id: &SessionId,
        id: &FormId,
    ) -> Result<FormDetail, KernelError> {
        let state = self.lock();
        let entry = state
            .forms
            .get(id)
            .filter(|entry| &entry.info.session_id == session_id)
            .ok_or_else(|| KernelError::FormNotFound(id.clone()))?;
        Ok(FormDetail {
            info: entry.info.clone(),
            state: entry.state.clone(),
        })
    }

    /// 答复表单：校验成功后广播 `form.replied` 并唤醒等待方。
    pub(crate) fn reply(
        &self,
        session_id: &SessionId,
        id: &FormId,
        answer: FormAnswer,
    ) -> Result<(), KernelError> {
        let mut state = self.lock();
        let entry = owned_pending(&mut state, session_id, id)?;
        validate_answer(&entry.info.fields, &answer)
            .map_err(|message| KernelError::FormInvalidAnswer {
                id: id.clone(),
                message,
            })?;
        self.bus.publish(Event::FormReplied {
            id: id.clone(),
            session_id: session_id.clone(),
            answer: answer.clone(),
        });
        let next = FormState::Answered { answer };
        entry.state = next.clone();
        if let Some(waiter) = entry.waiter.take() {
            let _ = waiter.send(next);
        }
        Ok(())
    }

    /// 取消表单：广播 `form.cancelled` 并唤醒等待方。
    pub(crate) fn cancel(
        &self,
        session_id: &SessionId,
        id: &FormId,
        message: Option<String>,
    ) -> Result<(), KernelError> {
        let mut state = self.lock();
        let entry = owned_pending(&mut state, session_id, id)?;
        self.bus.publish(Event::FormCancelled {
            id: id.clone(),
            session_id: session_id.clone(),
        });
        let next = FormState::Cancelled { message };
        entry.state = next.clone();
        if let Some(waiter) = entry.waiter.take() {
            let _ = waiter.send(next);
        }
        Ok(())
    }

    fn lock(&self) -> MutexGuard<'_, BrokerState> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

fn owned_pending<'a>(
    state: &'a mut BrokerState,
    session_id: &SessionId,
    id: &FormId,
) -> Result<&'a mut Entry, KernelError> {
    let entry = state
        .forms
        .get_mut(id)
        .filter(|entry| &entry.info.session_id == session_id)
        .ok_or_else(|| KernelError::FormNotFound(id.clone()))?;
    if !matches!(entry.state, FormState::Pending) {
        return Err(KernelError::FormAlreadySettled(id.clone()));
    }
    Ok(entry)
}

/// 校验表单字段定义；空字段、重复 key、非法 `when` 引用都在创建时拒绝。
pub(crate) fn validate_fields(fields: &[FormField]) -> Result<(), KernelError> {
    validate_fields_message(fields).map_err(|message| KernelError::FormInvalidForm { message })
}

fn validate_fields_message(fields: &[FormField]) -> Result<(), String> {
    if fields.is_empty() {
        return Err("Form must have at least one field".to_owned());
    }
    let mut keys = HashSet::new();
    let mut earlier: HashMap<&str, &FormField> = HashMap::new();
    for field in fields {
        let key = field.key();
        if !keys.insert(key) {
            return Err(format!("Duplicate form field key: {key}"));
        }
        if matches!(field, FormField::External(_)) {
            continue;
        }
        for when in field_when(field) {
            let Some(target) = earlier.get(when.key.as_str()) else {
                return Err(format!(
                    "Form field condition must reference an earlier field: {key} -> {}",
                    when.key
                ));
            };
            if let Err(reason) = validate_when(when, target) {
                return Err(format!("{reason}: {key} -> {}", when.key));
            }
        }
        earlier.insert(key, field);
    }
    Ok(())
}

fn field_when(field: &FormField) -> &[FormWhen] {
    match field {
        FormField::String(field) => field.when.as_deref().unwrap_or_default(),
        FormField::Number(field) | FormField::Integer(field) => {
            field.when.as_deref().unwrap_or_default()
        }
        FormField::Boolean(field) => field.when.as_deref().unwrap_or_default(),
        FormField::Multiselect(field) => field.when.as_deref().unwrap_or_default(),
        FormField::External(_) => &[],
    }
}

fn validate_when(when: &FormWhen, target: &FormField) -> Result<(), String> {
    match target {
        FormField::Boolean(_) => {
            if when.value.as_bool().is_none() {
                return Err("Form field condition value must be a boolean".to_owned());
            }
        }
        FormField::Number(_) | FormField::Integer(_) => {
            if when.value.as_number().is_none() {
                return Err("Form field condition value must be a number".to_owned());
            }
        }
        FormField::String(field) => {
            let Some(value) = when.value.as_str() else {
                return Err("Form field condition value must be a string".to_owned());
            };
            let closed = field.options.is_some() && !field.custom.unwrap_or(false);
            if closed
                && !field
                    .options
                    .as_ref()
                    .is_some_and(|options| options.iter().any(|option| option.value == value))
            {
                return Err("Form field condition value must be one of the field's options".to_owned());
            }
        }
        FormField::Multiselect(field) => {
            let Some(value) = when.value.as_str() else {
                return Err("Form field condition value must be a string".to_owned());
            };
            let closed = !field.custom.unwrap_or(false);
            if closed && !field.options.iter().any(|option| option.value == value) {
                return Err("Form field condition value must be one of the field's options".to_owned());
            }
        }
        FormField::External(_) => {}
    }
    Ok(())
}

/// 校验答复：未知字段、未激活字段、必填项缺失与字段格式都在此统一拒绝。
pub(crate) fn validate_answer(fields: &[FormField], answer: &FormAnswer) -> Result<(), String> {
    let by_key: HashMap<&str, &FormField> = fields
        .iter()
        .map(|field| (field.key(), field))
        .collect();
    for key in answer.keys() {
        if !by_key.contains_key(key.as_str()) {
            return Err(format!("Unknown form field: {key}"));
        }
    }
    for field in fields {
        if let FormField::External(field) = field {
            if answer.get(&field.key).and_then(FormValue::as_bool) != Some(true) {
                return Err(format!(
                    "External form field must be acknowledged: {}",
                    field.key
                ));
            }
            continue;
        }
        let active = is_active(field, answer);
        let value = answer.get(field.key());
        let Some(value) = value else {
            if field_required(field) && active {
                return Err(format!("Missing required form field: {}", field.key()));
            }
            continue;
        };
        if !active {
            return Err(format!("Form field is not active: {}", field.key()));
        }
        validate_field(field, value)?;
    }
    Ok(())
}

fn is_active(field: &FormField, answer: &FormAnswer) -> bool {
    field_when(field)
        .iter()
        .all(|when| matches_condition(when, answer.get(&when.key)))
}

fn matches_condition(when: &FormWhen, value: Option<&FormValue>) -> bool {
    let Some(value) = value else {
        return false;
    };
    let hit = match value {
        FormValue::Array(items) => match &when.value {
            FormValue::String(expected) => items.iter().any(|item| item == expected),
            _ => false,
        },
        _ => value == &when.value,
    };
    match when.op {
        FormWhenOp::Eq => hit,
        FormWhenOp::Neq => !hit,
    }
}

fn field_required(field: &FormField) -> bool {
    match field {
        FormField::String(field) => field.required.unwrap_or(false),
        FormField::Number(field) | FormField::Integer(field) => field.required.unwrap_or(false),
        FormField::Boolean(field) => field.required.unwrap_or(false),
        FormField::Multiselect(field) => field.required.unwrap_or(false),
        FormField::External(_) => false,
    }
}

fn validate_field(field: &FormField, value: &FormValue) -> Result<(), String> {
    match field {
        FormField::String(field) => validate_string_field(field, value),
        FormField::Number(field) => validate_number_field(field, value, false),
        FormField::Integer(field) => validate_number_field(field, value, true),
        FormField::Boolean(field) => validate_boolean_field(field, value),
        FormField::Multiselect(field) => validate_multiselect_field(field, value),
        FormField::External(_) => Ok(()),
    }
}

fn validate_string_field(field: &StringField, value: &FormValue) -> Result<(), String> {
    let key = &field.key;
    let Some(text) = value.as_str() else {
        return Err(format!("Expected string for form field: {key}"));
    };
    if field.required.unwrap_or(false) && text.is_empty() {
        return Err(format!("Missing required form field: {key}"));
    }
    let length = text.encode_utf16().count() as u64;
    if let Some(minimum) = field.min_length {
        if length < minimum {
            return Err(format!("Form field is too short: {key}"));
        }
    }
    if let Some(maximum) = field.max_length {
        if length > maximum {
            return Err(format!("Form field is too long: {key}"));
        }
    }
    if let Some(pattern) = &field.pattern {
        let regex = Regex::new(pattern)
            .map_err(|_| format!("Form field has invalid pattern: {key}"))?;
        if !regex.is_match(text) {
            return Err(format!("Form field does not match pattern: {key}"));
        }
    }
    if let Some(format) = field.format {
        let valid = match format {
            StringFormat::Email => is_email(text),
            StringFormat::Uri => is_uri(text),
            StringFormat::Date => is_date(text),
            StringFormat::DateTime => is_date_time(text),
        };
        if !valid {
            let label = match format {
                StringFormat::Email => "email",
                StringFormat::Uri => "URI",
                StringFormat::Date => "date",
                StringFormat::DateTime => "date-time",
            };
            return Err(format!("Expected {label} for form field: {key}"));
        }
    }
    if let Some(options) = &field.options {
        if !field.custom.unwrap_or(false)
            && !options.iter().any(|option| option.value == text)
        {
            return Err(format!("Invalid option for form field: {key}"));
        }
    }
    Ok(())
}

fn validate_number_field(
    field: &NumberField,
    value: &FormValue,
    integer: bool,
) -> Result<(), String> {
    let key = &field.key;
    let Some(number) = value.as_number() else {
        return Err(format!("Expected number for form field: {key}"));
    };
    if !number.is_finite() {
        return Err(format!("Expected number for form field: {key}"));
    }
    if integer && number.fract() != 0.0 {
        return Err(format!("Expected integer for form field: {key}"));
    }
    if let Some(minimum) = field.minimum {
        if number < minimum {
            return Err(format!("Form field is too small: {key}"));
        }
    }
    if let Some(maximum) = field.maximum {
        if number > maximum {
            return Err(format!("Form field is too large: {key}"));
        }
    }
    Ok(())
}

fn validate_boolean_field(field: &BooleanField, value: &FormValue) -> Result<(), String> {
    if value.as_bool().is_none() {
        return Err(format!(
            "Expected boolean for form field: {}",
            field.key
        ));
    }
    Ok(())
}

fn validate_multiselect_field(
    field: &MultiselectField,
    value: &FormValue,
) -> Result<(), String> {
    let key = &field.key;
    let Some(items) = value.as_array() else {
        return Err(format!("Expected string array for form field: {key}"));
    };
    if field.required.unwrap_or(false) && items.is_empty() {
        return Err(format!("Missing required form field: {key}"));
    }
    if let Some(minimum) = field.min_items {
        if (items.len() as u64) < minimum {
            return Err(format!("Too few selections for form field: {key}"));
        }
    }
    if let Some(maximum) = field.max_items {
        if items.len() as u64 > maximum {
            return Err(format!("Too many selections for form field: {key}"));
        }
    }
    if !field.custom.unwrap_or(false)
        && items
            .iter()
            .any(|item| !field.options.iter().any(|option| &option.value == item))
    {
        return Err(format!("Invalid option for form field: {key}"));
    }
    Ok(())
}

fn is_email(text: &str) -> bool {
    let Some((local, domain)) = text.split_once('@') else {
        return false;
    };
    if local.is_empty()
        || local.chars().any(|ch| ch.is_whitespace() || ch == '@')
        || domain.chars().any(|ch| ch.is_whitespace() || ch == '@')
    {
        return false;
    }
    let mut parts = domain.split('.');
    let Some(head) = parts.next() else {
        return false;
    };
    let mut tail = None;
    for part in parts {
        if part.is_empty() {
            return false;
        }
        tail = Some(part);
    }
    !head.is_empty() && tail.is_some()
}

fn is_uri(text: &str) -> bool {
    let Some((scheme, rest)) = text.split_once(':') else {
        return false;
    };
    let mut chars = scheme.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !first.is_ascii_alphabetic()
        || !chars.all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '+' | '-' | '.'))
    {
        return false;
    }
    !rest.is_empty() && !rest.chars().any(|ch| ch.is_whitespace() || ch.is_control())
}

fn is_date(text: &str) -> bool {
    let bytes = text.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return false;
    }
    let Some(year) = parse_digits(&bytes[0..4]) else {
        return false;
    };
    let Some(month) = parse_digits(&bytes[5..7]) else {
        return false;
    };
    let Some(day) = parse_digits(&bytes[8..10]) else {
        return false;
    };
    valid_calendar_date(year, month, day)
}

fn is_date_time(text: &str) -> bool {
    let mut parts = text.splitn(2, |ch| ch == 'T' || ch == 't' || ch == ' ');
    let Some(date) = parts.next() else {
        return false;
    };
    let Some(time) = parts.next() else {
        return false;
    };
    if !is_date(date) {
        return false;
    }
    let (time, offset) = split_zone(time);
    if let Some(offset) = offset {
        if !valid_offset(offset) {
            return false;
        }
    }
    let (time, _fraction) = match time.split_once('.') {
        Some((clock, fraction)) => {
            if fraction.is_empty() || !fraction.bytes().all(|byte| byte.is_ascii_digit()) {
                return false;
            }
            (clock, Some(fraction))
        }
        None => (time, None),
    };
    let fields: Vec<&str> = time.split(':').collect();
    if fields.len() < 2 || fields.len() > 3 {
        return false;
    }
    let Some(hour) = parse_digits(fields[0].as_bytes()) else {
        return false;
    };
    let Some(minute) = parse_digits(fields[1].as_bytes()) else {
        return false;
    };
    if hour > 23 || minute > 59 {
        return false;
    }
    if let Some(second) = fields.get(2) {
        let Some(second) = parse_digits(second.as_bytes()) else {
            return false;
        };
        if second > 59 {
            return false;
        }
    }
    true
}

fn split_zone(time: &str) -> (&str, Option<&str>) {
    if let Some(rest) = time.strip_suffix('Z').or_else(|| time.strip_suffix('z')) {
        return (rest, Some("Z"));
    }
    let Some(index) = time
        .char_indices()
        .rev()
        .find(|(_, ch)| *ch == '+' || *ch == '-')
        .map(|(index, _)| index)
    else {
        return (time, None);
    };
    let (clock, zone) = time.split_at(index);
    (clock, Some(zone))
}

fn valid_offset(offset: &str) -> bool {
    if offset.len() == 1 {
        return offset == "Z";
    }
    let bytes = offset.as_bytes();
    if bytes.len() != 6 || bytes[3] != b':' || !matches!(bytes[0], b'+' | b'-') {
        return false;
    }
    let Some(hour) = parse_digits(&bytes[1..3]) else {
        return false;
    };
    let Some(minute) = parse_digits(&bytes[4..6]) else {
        return false;
    };
    hour <= 23 && minute <= 59
}

fn parse_digits(bytes: &[u8]) -> Option<u32> {
    if bytes.is_empty() || !bytes.iter().all(u8::is_ascii_digit) {
        return None;
    }
    let mut value = 0u32;
    for byte in bytes {
        value = value * 10 + u32::from(byte - b'0');
    }
    Some(value)
}

fn valid_calendar_date(year: u32, month: u32, day: u32) -> bool {
    if !(1..=12).contains(&month) || day == 0 {
        return false;
    }
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = match month {
        2 => {
            if leap {
                29
            } else {
                28
            }
        }
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    day <= days
}
