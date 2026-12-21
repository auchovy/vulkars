//! 模型供应商、模型列表与扩展显示（对应 `packages/app/src/providers`）。

pub mod catalog;
pub mod connect;
pub mod models;

pub use connect::ConnectDialog;
pub use models::ModelList;
