// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 本地后台 CLI 服务的生命周期管理（对应 `packages/desktop/src/main/service`）。
//!
//! 负责 CLI 可执行文件的定位与暂存、后台服务启动与探活、sidecar 凭据以及子进程环境。

pub mod background;
pub mod cli_stage;
pub mod credentials;
pub mod probe;
pub mod shell_env;
