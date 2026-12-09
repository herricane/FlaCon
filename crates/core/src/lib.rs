//! FlaCon 内核。
//!
//! 阶段 1 依次加入 config / matcher / prober / selector / proxy / upstream / stats / engine。

pub mod catalog;
pub mod certs;
pub mod config;
pub mod matcher;
pub mod seeds;

/// 内核版本号（与 workspace 版本一致）。
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
