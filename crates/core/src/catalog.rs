//! Domain catalog (platforms.toml): platform → group → domains.

use std::collections::HashSet;

use anyhow::{Context, Result, bail};
use serde::Deserialize;

use crate::certs;
use crate::matcher::{Matcher, Pattern};

/// Built-in catalog, compiled into the binary.
const BUILTIN: &str = include_str!("../../../data/platforms.toml");

/// Platform ID that selects every platform in the catalog.
pub const ALL: &str = "all";

/// Protocol spoken by a group's nodes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Scheme {
    #[default]
    Https,
    Http,
}

impl Scheme {
    pub fn default_port(self) -> u16 {
        match self {
            Scheme::Https => 443,
            Scheme::Http => 80,
        }
    }
}

/// A group: domains served by the same CDN edge cluster.
#[derive(Debug, Clone)]
pub struct Group {
    pub id: String,
    pub description: String,
    pub domains: Vec<Pattern>,
    /// Domain used as SNI and Host when probing and verifying.
    pub probe_host: String,
    pub scheme: Scheme,
    /// Bundled CA name (see [`certs::BUILTIN`]); None means the public roots.
    pub tls_ca: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Platform {
    pub id: String,
    pub name: String,
    /// How to point the console at the proxy, one entry per console model. `{host}` and `{port}`
    /// in the steps are replaced with the proxy address.
    pub setup: Vec<Setup>,
    pub groups: Vec<Group>,
}

/// Proxy setup instructions for one console model.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Setup {
    pub console: String,
    /// Menu path to the proxy settings.
    pub path: String,
    /// Values to enter, with `{host}` / `{port}` placeholders.
    pub values: String,
}

impl Setup {
    /// The values line with the proxy address filled in.
    pub fn values_for(&self, host: &str, port: u16) -> String {
        self.values
            .replace("{host}", host)
            .replace("{port}", &port.to_string())
    }
}

#[derive(Debug, Clone)]
pub struct Catalog {
    pub platforms: Vec<Platform>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawCatalog {
    platforms: Vec<RawPlatform>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawPlatform {
    id: String,
    name: String,
    #[serde(default)]
    setup: Vec<Setup>,
    groups: Vec<RawGroup>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawGroup {
    id: String,
    #[serde(default)]
    description: String,
    domains: Vec<String>,
    probe_host: Option<String>,
    #[serde(default)]
    scheme: Scheme,
    tls_ca: Option<String>,
}

impl Catalog {
    /// The built-in catalog.
    pub fn builtin() -> Result<Self> {
        Self::from_toml(BUILTIN).context("built-in platforms.toml is invalid")
    }

    /// Parses and validates platforms.toml content.
    pub fn from_toml(text: &str) -> Result<Self> {
        let raw: RawCatalog = toml::from_str(text).context("malformed platforms.toml")?;
        let mut platform_ids = HashSet::new();
        let mut group_ids = HashSet::new();
        let mut platforms = Vec::with_capacity(raw.platforms.len());
        for p in raw.platforms {
            if !platform_ids.insert(p.id.clone()) {
                bail!("duplicate platform ID {:?}", p.id);
            }
            let mut groups = Vec::with_capacity(p.groups.len());
            for g in p.groups {
                if !group_ids.insert(g.id.clone()) {
                    bail!("duplicate group ID {:?}", g.id);
                }
                groups.push(Group::from_raw(g)?);
            }
            platforms.push(Platform {
                id: p.id,
                name: p.name,
                setup: p.setup,
                groups,
            });
        }
        let catalog = Catalog { platforms };
        // Check for domains shared across groups
        catalog.matcher_for(catalog.platforms.iter())?;
        Ok(catalog)
    }

    pub fn platform(&self, id: &str) -> Option<&Platform> {
        self.platforms.iter().find(|p| p.id == id)
    }

    /// Returns the enabled platforms by ID; [`ALL`] selects every platform.
    /// Fails on an unknown ID.
    pub fn select(&self, ids: &[String]) -> Result<Vec<&Platform>> {
        if ids.iter().any(|id| id == ALL) {
            return Ok(self.platforms.iter().collect());
        }
        let mut out: Vec<&Platform> = Vec::with_capacity(ids.len());
        for id in ids {
            let p = self.platform(id).with_context(|| {
                let known: Vec<_> = self.platforms.iter().map(|p| p.id.as_str()).collect();
                format!(
                    "unknown platform {id:?}; available: {}, or {ALL}",
                    known.join(", ")
                )
            })?;
            if !out.iter().any(|q| q.id == p.id) {
                out.push(p);
            }
        }
        Ok(out)
    }

    /// Builds the domain matcher for the given platforms.
    pub fn matcher_for<'a>(
        &self,
        platforms: impl IntoIterator<Item = &'a Platform>,
    ) -> Result<Matcher> {
        let rules: Vec<_> = platforms
            .into_iter()
            .flat_map(|p| &p.groups)
            .flat_map(|g| g.domains.iter().map(move |d| (d, g.id.as_str())))
            .collect();
        Matcher::new(rules)
    }
}

impl Group {
    fn from_raw(g: RawGroup) -> Result<Self> {
        let ctx = || format!("group {:?}", g.id);
        if g.domains.is_empty() {
            bail!("{}: domains must not be empty", ctx());
        }
        let domains = g
            .domains
            .iter()
            .map(|d| Pattern::parse(d))
            .collect::<Result<Vec<_>>>()
            .with_context(ctx)?;
        let probe_host = match &g.probe_host {
            Some(h) => match Pattern::parse(h).with_context(ctx)? {
                Pattern::Exact(h) => h,
                Pattern::Subdomains(_) => bail!("{}: probe_host must not be a wildcard", ctx()),
            },
            None => domains
                .iter()
                .find_map(|d| match d {
                    Pattern::Exact(h) => Some(h.clone()),
                    Pattern::Subdomains(_) => None,
                })
                .with_context(|| {
                    format!(
                        "{}: all domains are wildcards, so probe_host is required",
                        ctx()
                    )
                })?,
        };
        if let Some(ca) = &g.tls_ca {
            if g.scheme == Scheme::Http {
                bail!("{}: an http group cannot set tls_ca", ctx());
            }
            if certs::builtin_pem(ca).is_none() {
                bail!("{}: unknown bundled CA {ca:?}", ctx());
            }
        }
        Ok(Group {
            id: g.id,
            description: g.description,
            domains,
            probe_host,
            scheme: g.scheme,
            tls_ca: g.tls_ca,
        })
    }

    pub fn port(&self) -> u16 {
        self.scheme.default_port()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_catalog_is_valid() {
        let c = Catalog::builtin().unwrap();
        let switch = c.platform("switch").unwrap();
        assert!(!switch.groups.is_empty());
        let m = c
            .matcher_for(c.select(&["switch".into()]).unwrap())
            .unwrap();
        assert_eq!(
            m.lookup("atum.hac.lp1.d4c.nintendo.net"),
            Some("switch-atum")
        );
        assert_eq!(
            m.lookup("atum.p01.lp1.d4c.srv.nintendo.net"),
            Some("switch2-atum")
        );
        assert_eq!(
            m.lookup("atum-5a8.p01.lp1.d4c.srv.nintendo.net"),
            Some("switch2-fastly")
        );
        assert_eq!(m.lookup("www.nintendo.com"), None);
        // Switch 1 hosts use Nintendo's G3 CA, Switch 2 hosts the G4 one, except on Fastly,
        // which presents a public certificate
        for g in &switch.groups {
            let ca = match g.id.as_str() {
                "switch2-fastly" => None,
                id if id.starts_with("switch2-") => Some("nintendo-root-g4"),
                _ => Some("nintendo-class2-g3"),
            };
            assert_eq!(g.tls_ca.as_deref(), ca, "{}", g.id);
            assert_eq!(g.port(), 443);
        }
        let ps = c.platform("ps").unwrap();
        for g in &ps.groups {
            assert_eq!(g.port(), 80, "{}", g.id);
        }
        // Every platform tells users how to set up each console, with the address filled in
        for p in &c.platforms {
            assert!(!p.setup.is_empty(), "{} has no setup steps", p.id);
            for s in &p.setup {
                let v = s.values_for("192.168.1.2", 8080);
                assert!(v.contains("192.168.1.2") && v.contains("8080"), "{v}");
            }
        }
    }

    #[test]
    fn unknown_platform_is_error() {
        let c = Catalog::builtin().unwrap();
        assert!(c.select(&["xbox".into()]).is_err());
        assert_eq!(c.select(&[ALL.into()]).unwrap().len(), c.platforms.len());
        assert_eq!(
            c.select(&["switch".into(), "switch".into()]).unwrap().len(),
            1
        );
    }

    fn parse(groups: &str) -> Result<Catalog> {
        Catalog::from_toml(&format!(
            "[[platforms]]\nid = \"p\"\nname = \"P\"\n{groups}"
        ))
    }

    #[test]
    fn probe_host_defaults_to_first_exact() {
        let c = parse("[[platforms.groups]]\nid = \"g\"\ndomains = [\"*.x.com\", \"a.x.com\"]\n")
            .unwrap();
        assert_eq!(c.platforms[0].groups[0].probe_host, "a.x.com");
    }

    #[test]
    fn invalid_groups_are_rejected() {
        let cases = [
            // Only wildcards and no probe_host
            "[[platforms.groups]]\nid = \"g\"\ndomains = [\"*.x.com\"]\n",
            // Empty domains
            "[[platforms.groups]]\nid = \"g\"\ndomains = []\n",
            // Unknown CA
            "[[platforms.groups]]\nid = \"g\"\ndomains = [\"a.com\"]\ntls_ca = \"nope\"\n",
            // http + tls_ca
            "[[platforms.groups]]\nid = \"g\"\ndomains = [\"a.com\"]\nscheme = \"http\"\ntls_ca = \"nintendo-class2-g3\"\n",
            // Duplicate group ID
            "[[platforms.groups]]\nid = \"g\"\ndomains = [\"a.com\"]\n[[platforms.groups]]\nid = \"g\"\ndomains = [\"b.com\"]\n",
            // Domain in two groups
            "[[platforms.groups]]\nid = \"g1\"\ndomains = [\"a.com\"]\n[[platforms.groups]]\nid = \"g2\"\ndomains = [\"a.com\"]\n",
            // Unknown field
            "[[platforms.groups]]\nid = \"g\"\ndomains = [\"a.com\"]\nfoo = 1\n",
        ];
        for case in cases {
            assert!(parse(case).is_err(), "should fail:\n{case}");
        }
    }
}
