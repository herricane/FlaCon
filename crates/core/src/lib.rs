//! FlaCon core.

pub mod candidates;
pub mod catalog;
pub mod certs;
pub mod config;
pub mod config_file;
pub mod discovery;
pub mod doh;
pub mod domain_log;
pub mod engine;
pub mod http1;
pub mod matcher;
pub mod net;
pub mod netenv;
pub mod prober;
pub mod proxy;
pub mod remote;
pub mod seeds;
pub mod selector;
pub mod session;
pub mod stats;
pub mod tls;
pub mod upstream;

/// Core version (same as the workspace version).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
