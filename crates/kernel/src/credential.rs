// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 凭据服务（对应 TS `Credential`）：存储、选择、激活与删除。
//!
//! 每个集成（integration）同时最多有一条 `active` 凭据；列表始终按创建顺序
//! 返回，`active` 由当前选择推导，切换只发布 `credential.switched`。

use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::sync::Arc;

use protocol::credential::{CredentialCreateInput, CredentialEntry, CredentialUpdate, CredentialValue};
use protocol::event::Event;
use protocol::id::CredentialId;

use crate::bus::EventBus;
use crate::clock::now_millis;
use crate::error::KernelError;
use crate::ids;
use crate::store::{CredentialRecord, SessionStore};

/// 凭据读写与事件发布。
#[derive(Clone)]
pub(crate) struct CredentialService {
    store: Arc<dyn SessionStore>,
    bus: EventBus,
}

impl CredentialService {
    pub(crate) fn new(store: Arc<dyn SessionStore>, bus: EventBus) -> Self {
        Self { store, bus }
    }

    /// 全部凭据，按创建顺序升序；`active` 反映集成当前选择。
    pub(crate) fn list(&self) -> Result<Vec<CredentialEntry>, KernelError> {
        let rows = self.store.credentials()?;
        let selected = selected_map(&rows);
        Ok(rows
            .into_iter()
            .map(|row| {
                let active = selected
                    .get(&row.integration_id)
                    .is_some_and(|id| id == &row.id);
                entry(row, active)
            })
            .collect())
    }

    /// 某个集成当前选中的凭据值。
    pub(crate) fn selected_value(
        &self,
        integration_id: &str,
    ) -> Result<Option<CredentialValue>, KernelError> {
        Ok(self
            .store
            .credential_current(integration_id)?
            .map(|row| row.value))
    }

    pub(crate) fn create(
        &self,
        input: CredentialCreateInput,
    ) -> Result<CredentialEntry, KernelError> {
        let id = input
            .id
            .clone()
            .unwrap_or_else(ids::credential_id);
        if self.store.credential(&id)?.is_some() {
            return Err(KernelError::CredentialExists(id));
        }
        let now = now_millis();
        let current = self.store.credential_current(&input.integration_id)?;
        let activate = input.activate != Some(false) || current.is_none();
        if activate {
            self.store
                .deactivate_credentials(&input.integration_id, now)?;
        } else if let Some(current) = &current {
            // 旧库中可能没有 active 标志；插入较新的未激活记录前先固定当前选择。
            if !current.active {
                self.store
                    .set_credential_active(&current.id, true, now)?;
            }
        }
        let record = CredentialRecord {
            id: id.clone(),
            integration_id: input.integration_id.clone(),
            label: input.label.unwrap_or_else(|| "default".to_owned()),
            value: input.value,
            active: activate,
            time_created: now,
            time_updated: now,
        };
        self.store.insert_credential(&record)?;
        self.bus.publish(Event::CredentialUpdated {});
        if activate {
            self.bus.publish(Event::CredentialSwitched {
                integration_id: input.integration_id.clone(),
                credential_id: Some(id.clone()),
            });
        }
        Ok(entry(record, activate))
    }

    /// 激活指定凭据；已激活或不存在时幂等无事件。
    pub(crate) fn activate(&self, id: &CredentialId) -> Result<(), KernelError> {
        let Some(row) = self.store.credential(id)? else {
            return Ok(());
        };
        let active = self.store.credential_current(&row.integration_id)?;
        if active.as_ref().is_some_and(|current| &current.id == id) {
            return Ok(());
        }
        let now = now_millis();
        self.store
            .deactivate_credentials(&row.integration_id, now)?;
        self.store.set_credential_active(id, true, now)?;
        self.bus.publish(Event::CredentialSwitched {
            integration_id: row.integration_id,
            credential_id: Some(id.clone()),
        });
        Ok(())
    }

    /// 更新标签或值；仅标签实际变化时发布 `credential.updated`。
    pub(crate) fn update(
        &self,
        id: &CredentialId,
        update: &CredentialUpdate,
    ) -> Result<(), KernelError> {
        if update.label.is_none() && update.value.is_none() {
            return Ok(());
        }
        let Some(row) = self.store.credential(id)? else {
            return Ok(());
        };
        if update.label.as_deref() == Some(row.label.as_str()) && update.value.is_none() {
            return Ok(());
        }
        let label_changed = update
            .label
            .as_deref()
            .is_some_and(|label| label != row.label);
        self.store
            .update_credential(id, update.label.as_deref(), update.value.as_ref())?;
        if label_changed {
            self.bus.publish(Event::CredentialUpdated {});
        }
        Ok(())
    }

    /// 删除凭据；若删除的是当前选中项，选取同集成最新剩余项接替。
    pub(crate) fn remove(&self, id: &CredentialId) -> Result<(), KernelError> {
        let Some(row) = self.store.credential(id)? else {
            return Ok(());
        };
        let active = self.store.credential_current(&row.integration_id)?;
        let was_active = active.as_ref().is_some_and(|current| &current.id == id);
        self.store.delete_credential(id)?;

        let switched = if was_active && !row.integration_id.is_empty() {
            let replacement = self
                .store
                .credentials()?
                .into_iter()
                .filter(|item| item.integration_id == row.integration_id)
                .max_by(|left, right| {
                    left.time_created
                        .cmp(&right.time_created)
                        .then_with(|| left.id.as_str().cmp(right.id.as_str()))
                });
            match replacement {
                Some(replacement) => {
                    let now = now_millis();
                    self.store
                        .deactivate_credentials(&row.integration_id, now)?;
                    self.store
                        .set_credential_active(&replacement.id, true, now)?;
                    Some(Some(replacement.id))
                }
                None => Some(None),
            }
        } else {
            None
        };

        self.bus.publish(Event::CredentialUpdated {});
        if let Some(credential_id) = switched {
            self.bus.publish(Event::CredentialSwitched {
                integration_id: row.integration_id,
                credential_id,
            });
        }
        Ok(())
    }
}

fn entry(row: CredentialRecord, active: bool) -> CredentialEntry {
    CredentialEntry {
        id: row.id,
        integration_id: row.integration_id,
        label: row.label,
        active,
        value: row.value,
    }
}

/// 每个集成当前选中的凭据：`active`、创建时间、`id` 依次降序取第一。
fn selected_map(rows: &[CredentialRecord]) -> BTreeMap<String, CredentialId> {
    let mut best: BTreeMap<&str, &CredentialRecord> = BTreeMap::new();
    for row in rows {
        best.entry(row.integration_id.as_str())
            .and_modify(|current| {
                if credential_order(current, row) == Ordering::Less {
                    *current = row;
                }
            })
            .or_insert(row);
    }
    best.into_iter()
        .map(|(integration_id, row)| (integration_id.to_owned(), row.id.clone()))
        .collect()
}

fn credential_order(left: &CredentialRecord, right: &CredentialRecord) -> Ordering {
    left.active
        .cmp(&right.active)
        .then_with(|| left.time_created.cmp(&right.time_created))
        .then_with(|| left.id.as_str().cmp(right.id.as_str()))
}
