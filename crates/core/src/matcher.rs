//! 域名匹配：判断主机访问的域名是否属于某个加速组。

use std::collections::HashMap;

use anyhow::{Result, bail};

/// 解析后的域名规则。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pattern {
    /// 精确匹配 `a.b.c`。
    Exact(String),
    /// `*.b.c`：匹配 `b.c` 的任意子域，不含 `b.c` 本身。存的是 `b.c`。
    Subdomains(String),
}

impl Pattern {
    /// 解析一条规则：转小写、去掉末尾的点，并检查格式。
    pub fn parse(raw: &str) -> Result<Self> {
        let s = normalize(raw);
        let (wild, base) = match s.strip_prefix("*.") {
            Some(base) => (true, base),
            None => (false, s.as_str()),
        };
        if base.is_empty() || base.contains('*') {
            bail!("域名规则无效：{raw:?}（通配符只能以 \"*.\" 开头）");
        }
        for label in base.split('.') {
            let ok = !label.is_empty()
                && label.len() <= 63
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
            if !ok {
                bail!("域名规则无效：{raw:?}");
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

/// 统一域名形式：转小写、去掉末尾的点。
pub fn normalize(host: &str) -> String {
    host.trim().trim_end_matches('.').to_ascii_lowercase()
}

/// 域名 → 组 ID 的匹配器。精确规则优先，其次取最长的通配后缀。
#[derive(Debug, Default, Clone)]
pub struct Matcher {
    exact: HashMap<String, String>,
    /// (后缀 "b.c", 组 ID)，按后缀长度从长到短排序。
    subdomains: Vec<(String, String)>,
}

impl Matcher {
    /// 由 (规则, 组 ID) 构建。同一域名出现在两个组时报错。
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
                bail!("域名 {key:?} 同时属于组 {prev:?} 和 {group:?}");
            }
        }
        m.subdomains
            .sort_by_key(|(s, _)| std::cmp::Reverse(s.len()));
        Ok(m)
    }

    /// 查域名所属的组 ID；不属于任何组则返回 None（应正常解析直连）。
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
            assert!(Pattern::parse(bad).is_err(), "{bad:?} 应当无效");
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
        // 最长后缀优先
        assert_eq!(m.lookup("sun.hac.lp1.d4c.nintendo.net"), Some("d4c"));
        assert_eq!(m.lookup("ctest.cdn.nintendo.net"), Some("any"));
        // 通配不含本身，也不能只是字符串后缀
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
