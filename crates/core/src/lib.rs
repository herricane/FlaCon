//! FlaCon 内核。
//!
//! 阶段 0 只是空壳；阶段 1 起依次加入
//! config / matcher / discovery / prober / selector / proxy / upstream / stats / engine。

/// 内核版本号（与 workspace 版本一致）。
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_is_set() {
        assert!(!VERSION.is_empty());
    }
}
