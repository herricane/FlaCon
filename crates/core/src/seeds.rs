//! Seed IPs (seeds.json): known edge nodes for each group, a fallback source of candidates.

use std::collections::HashMap;
use std::net::IpAddr;

use anyhow::{Context, Result, bail};
use serde::Deserialize;

/// Built-in seeds, compiled into the binary.
const BUILTIN: &str = include_str!("../../../data/seeds.json");

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Seeds {
    pub version: u32,
    /// Generation date (YYYY-MM-DD).
    pub generated: String,
    /// Group ID → IPs. Groups not in the catalog are ignored.
    pub groups: HashMap<String, Vec<IpAddr>>,
}

impl Seeds {
    pub fn builtin() -> Result<Self> {
        Self::from_json(BUILTIN).context("built-in seeds.json is invalid")
    }

    pub fn from_json(text: &str) -> Result<Self> {
        let seeds: Seeds = serde_json::from_str(text).context("malformed seeds.json")?;
        if seeds.version != 1 {
            bail!("unsupported seeds.json version: {}", seeds.version);
        }
        Ok(seeds)
    }

    /// Seed IPs for a group; empty if there are none.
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
                assert!(
                    !seeds.for_group(&g.id).is_empty(),
                    "group {} has no seeds",
                    g.id
                );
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
