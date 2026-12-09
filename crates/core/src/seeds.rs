//! 种子 IP（seeds.json）：各加速组的已知边缘节点，作为候选 IP 的兜底来源。

use std::collections::HashMap;
use std::net::IpAddr;

use anyhow::{Context, Result, bail};
use serde::Deserialize;

/// 内置种子，编译进二进制。
const BUILTIN: &str = include_str!("../../../data/seeds.json");

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Seeds {
    pub version: u32,
    /// 生成日期（YYYY-MM-DD）。
    pub generated: String,
    /// 组 ID → IP 列表。不在域名池里的组会被忽略。
    pub groups: HashMap<String, Vec<IpAddr>>,
}

impl Seeds {
    pub fn builtin() -> Result<Self> {
        Self::from_json(BUILTIN).context("内置 seeds.json 无效")
    }

    pub fn from_json(text: &str) -> Result<Self> {
        let seeds: Seeds = serde_json::from_str(text).context("seeds.json 格式错误")?;
        if seeds.version != 1 {
            bail!("不支持的 seeds.json 版本：{}", seeds.version);
        }
        Ok(seeds)
    }

    /// 某组的种子 IP；没有则为空。
    pub fn for_group(&self, group: &str) -> &[IpAddr] {
        self.groups.get(group).map_or(&[], Vec::as_slice)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::Catalog;

    #[test]
    fn builtin_seeds_cover_builtin_groups() {
        let seeds = Seeds::builtin().unwrap();
        let catalog = Catalog::builtin().unwrap();
        for p in &catalog.platforms {
            for g in &p.groups {
                assert!(!seeds.for_group(&g.id).is_empty(), "组 {} 没有种子", g.id);
            }
        }
        assert!(seeds.for_group("nope").is_empty());
    }

    #[test]
    fn rejects_bad_input() {
        assert!(Seeds::from_json(r#"{"version":2,"generated":"","groups":{}}"#).is_err());
        assert!(Seeds::from_json(r#"{"version":1,"generated":"","groups":{"g":["x"]}}"#).is_err());
        let ok =
            Seeds::from_json(r#"{"version":1,"generated":"","groups":{"g":["1.2.3.4","::1"]}}"#)
                .unwrap();
        assert_eq!(ok.for_group("g").len(), 2);
    }
}
