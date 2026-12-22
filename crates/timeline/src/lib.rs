// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 会话时间线投影的纯逻辑实现。
//!
//! 对应 `packages/session-ui/src/answer` 与 `packages/session-ui/src/timeline`
//! 中的 TypeScript 投影算法：不依赖 UI、网络与存储，只接收消息窗口并输出
//! 可序列化的快照或行列表。

pub mod answer;
pub mod detail;
pub mod message;
pub mod projection;
pub mod row;
pub mod shared;
pub mod tool;
pub mod turn_phase;
pub mod types;
