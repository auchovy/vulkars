// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 短暂的一次性配对码（对应 `packages/server/src/pairing.ts`）。

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use protocol::server::PairingCode;

const TTL: Duration = Duration::from_secs(5 * 60);
const MAX_CODES: usize = 1_000;

/// 进程内配对码表：5 分钟过期，使用一次后立即作废。
#[derive(Clone, Default)]
pub(crate) struct PairingStore {
    codes: Arc<Mutex<HashMap<String, Instant>>>,
}

impl PairingStore {
    pub(crate) fn issue(&self) -> Result<PairingCode, String> {
        let mut bytes = [0u8; 16];
        getrandom::fill(&mut bytes).map_err(|error| error.to_string())?;
        let code = URL_SAFE_NO_PAD.encode(bytes);
        let now = Instant::now();
        let mut codes = self
            .codes
            .lock()
            .map_err(|_| "pairing store is poisoned".to_owned())?;
        codes.retain(|_, deadline| *deadline > now);
        if codes.len() >= MAX_CODES {
            let oldest = codes
                .iter()
                .min_by_key(|(_, deadline)| **deadline)
                .map(|(code, _)| code.clone());
            if let Some(oldest) = oldest {
                codes.remove(&oldest);
            }
        }
        codes.insert(code.clone(), now + TTL);
        Ok(PairingCode {
            code,
            expires_in: TTL.as_secs(),
        })
    }

    pub(crate) fn consume(&self, code: &str) -> bool {
        let Ok(mut codes) = self.codes.lock() else {
            return false;
        };
        codes
            .remove(code)
            .is_some_and(|deadline| Instant::now() < deadline)
    }
}
