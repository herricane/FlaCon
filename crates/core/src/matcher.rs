//! Domain matching: decides which group, if any, a requested domain belongs to.

use std::collections::HashMap;

use anyhow::{Result, bail};

/// A parsed domain rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pattern {
    /// Matches exactly `a.b.c`.
    Exact(String),
    /// `*.b.c`: matches any subdomain of `b.c`, but not `b.c` itself. Stores `b.c`.
    Subdomains(String),
}

impl Pattern {
    /// Parses a rule: lowercases it, strips a trailing dot and validates the format.
    pub fn parse(raw: &str) -> Result<Self> {
        let s = normalize(raw);
        let (wild, base) = match s.strip_prefix("*.") {
            Some(base) => (true, base),
            None => (false, s.as_str()),
        };
        if base.is_empty() || base.contains('*') {
            bail!("invalid domain rule {raw:?} (a wildcard must be a leading \"*.\")");
        }
        for label in base.split('.') {
            let ok = !label.is_empty()
                && label.len() <= 63
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
            if !ok {
                bail!("invalid domain rule {raw:?}");
            }
        }
        let base = base.to_owned();
        Ok(if wild {
            Pattern::Subdomains(base)
        } else {
            Pattern::Exact(base)
        })
    }
}

/// Normalizes a domain: lowercase, no trailing dot.
pub fn normalize(host: &str) -> String {
    host.trim().trim_end_matches('.').to_ascii_lowercase()
}

/// Maps domains to group IDs. Exact rules win, then the longest wildcard suffix.
#[derive(Debug, Default, Clone)]
pub struct Matcher {
    exact: HashMap<String, String>,
    /// (suffix "b.c", group ID), sorted by suffix length, longest first.
    subdomains: Vec<(String, String)>,
}

impl Matcher {
    /// Builds from (rule, group ID) pairs. Fails if a domain appears in two groups.
    pub fn new<'a>(rules: impl IntoIterator<Item = (&'a Pattern, &'a str)>) -> Result<Self> {
        let mut m = Matcher::default();
        for (pattern, group) in rules {
            let (key, prev) = match pattern {
                Pattern::Exact(d) => (d, m.exact.insert(d.clone(), group.to_owned())),
                Pattern::Subdomains(d) => {
                    let prev = m
                        .subdomains
                        .iter()
                        .find(|(s, _)| s == d)
                        .map(|(_, g)| g.clone());
                    if prev.is_none() {
                        m.subdomains.push((d.clone(), group.to_owned()));
                    }
                    (d, prev)
                }
            };
            if let Some(prev) = prev {
                bail!("domain {key:?} belongs to both group {prev:?} and {group:?}");
            }
        }
        m.subdomains
            .sort_by_key(|(s, _)| std::cmp::Reverse(s.len()));
        Ok(m)
    }

    /// Returns the domain's group ID, or None if it belongs to no group (resolve and connect directly).
    pub fn lookup(&self, host: &str) -> Option<&str> {
        let host = normalize(host);
        if let Some(g) = self.exact.get(&host) {
            return Some(g);
        }
        self.subdomains
            .iter()
            .find(|(suffix, _)| {
                host.len() > suffix.len() + 1
                    && host.ends_with(suffix.as_str())
                    && host.as_bytes()[host.len() - suffix.len() - 1] == b'.'
            })
            .map(|(_, g)| g.as_str())
    }

    pub fn is_empty(&self) -> bool {
        self.exact.is_empty() && self.subdomains.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn matcher(rules: &[(&str, &str)]) -> Matcher {
        let parsed: Vec<_> = rules
            .iter()
            .map(|(p, g)| (Pattern::parse(p).unwrap(), *g))
            .collect();
        Matcher::new(parsed.iter().map(|(p, g)| (p, *g))).unwrap()
    }

    #[test]
    fn parse_patterns() {
        assert_eq!(
            Pattern::parse("Atum.Example.COM.").unwrap(),
            Pattern::Exact("atum.example.com".into())
        );
        assert_eq!(
            Pattern::parse("*.example.com").unwrap(),
            Pattern::Subdomains("example.com".into())
        );
        for bad in ["", "*.", "*", "a.*.com", "a..com", "a b.com", "*.*.com"] {
            assert!(Pattern::parse(bad).is_err(), "{bad:?} should be invalid");
        }
    }

    #[test]
    fn exact_and_wildcard() {
        let m = matcher(&[
            ("atum.hac.lp1.d4c.nintendo.net", "atum"),
            ("*.d4c.nintendo.net", "d4c"),
            ("*.nintendo.net", "any"),
        ]);
        assert_eq!(m.lookup("atum.hac.lp1.d4c.nintendo.net"), Some("atum"));
        assert_eq!(m.lookup("ATUM.hac.lp1.d4c.nintendo.net."), Some("atum"));
        // The longest suffix wins
        assert_eq!(m.lookup("sun.hac.lp1.d4c.nintendo.net"), Some("d4c"));
        assert_eq!(m.lookup("ctest.cdn.nintendo.net"), Some("any"));
        // A wildcard excludes the domain itself and must match on a label boundary
        assert_eq!(m.lookup("nintendo.net"), None);
        assert_eq!(m.lookup("evilnintendo.net"), None);
        assert_eq!(m.lookup("example.com"), None);
    }

    #[test]
    fn duplicate_domain_is_error() {
        let a = Pattern::parse("a.com").unwrap();
        let w = Pattern::parse("*.a.com").unwrap();
        assert!(Matcher::new([(&a, "g1"), (&a, "g2")]).is_err());
        assert!(Matcher::new([(&w, "g1"), (&w, "g2")]).is_err());
        assert!(Matcher::new([(&a, "g1"), (&w, "g2")]).is_ok());
    }
}
