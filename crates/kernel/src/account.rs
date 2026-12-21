// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 账号存储服务（对应 TS `account` / `account_state` 表）。

use std::sync::Arc;

use protocol::account::{AccountInfo, AccountState};

use crate::error::KernelError;
use crate::store::SessionStore;

/// 账号与当前选中状态的读写封装。
#[allow(dead_code)]
pub(crate) struct AccountService {
    store: Arc<dyn SessionStore>,
}

#[allow(dead_code)]
impl AccountService {
    pub(crate) fn new(store: Arc<dyn SessionStore>) -> Self {
        Self { store }
    }

    pub(crate) fn list(&self) -> Result<Vec<AccountInfo>, KernelError> {
        self.store.accounts()
    }

    pub(crate) fn get(&self, id: &str) -> Result<Option<AccountInfo>, KernelError> {
        self.store.account(id)
    }

    pub(crate) fn save(&self, account: &AccountInfo) -> Result<(), KernelError> {
        self.store.save_account(account)
    }

    pub(crate) fn remove(&self, id: &str) -> Result<bool, KernelError> {
        self.store.delete_account(id)
    }

    pub(crate) fn state(&self) -> Result<AccountState, KernelError> {
        self.store.account_state()
    }

    pub(crate) fn save_state(&self, state: &AccountState) -> Result<(), KernelError> {
        self.store.save_account_state(state)
    }
}
