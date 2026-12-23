// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! Vulkars 后端内核（由原 backend core 收敛而来）。
//!
//! 边界约定：
//! - 所有 AI 活动——会话回合、模型推理、工具调用、权限审批——只在 kernel 内发生；
//!   其他 crate（server、UI 等）只能通过 [`Kernel`] 提交命令并订阅 [`Event`]。
//! - 模型供应商协议适配与网络请求统一由 `ai` crate 发出，内核经 `provider` 目录解析后调用；
//!   工具执行只经 `tool` 模块的执行边界；外部 crate 不能直接持有或调用它们。
//! - 模块按职责拆分：配置、凭据、账号、shell、错误、ID、会话状态、持久化、事件总线、
//!   命令分派、运行时、回合执行、模型目录与解析、provider、工具、权限，各自只做一件事。
mod account;
mod agent;
mod bus;
mod clock;
mod command;
mod compaction;
mod config;
mod context;
mod credential;
mod diff;
mod error;
mod form;
mod ids;
mod queue;
mod integration;
mod kernel;
mod model;
mod permission;
mod plugin;
mod prompt;
mod provider;
mod runner;
mod runtime;
mod session;
mod shell;
mod step_title;
mod store;
mod title;
mod tool;

pub use bus::LogEvent;
pub use config::{KernelConfig, ProviderConfig, global_directory, variable};
pub use error::KernelError;
pub use kernel::Kernel;
pub use protocol::event::Event;
pub use protocol::id::{MessageId, PermissionId, SessionId, TurnId};
pub use protocol::message::{ContentPart, Message, Role, ToolCall, ToolResult};
pub use protocol::model::{ModelRef, ProviderId, TokenUsage};
pub use protocol::permission::{PermissionReply, PermissionRequest};
pub use protocol::session::{SessionInfo, SessionSnapshot};
